//! Cross-process pixel transport for the TSF-owned candidate presenter.
//!
//! The disposable renderer still owns layout, theme, fonts and hit testing.
//! When an immersive/AppContainer host requires an in-process owned window,
//! the renderer paints the same frame into a shared 32-bpp DIB and publishes
//! its metadata over the existing renderer protocol. TSF only copies the
//! pixels into its minimal presenter window.
//!
//! Layout is fixed-width and architecture neutral so x86 TSF and x64 renderer
//! can share one mapping. Slots are double-buffered and guarded by a sequence
//! number; a reader that loses a race skips that frame instead of displaying
//! torn pixels.

#![cfg(windows)]

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering, fence};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS,
    MapViewOfFile, MapViewOfFileFromApp, OpenFileMappingFromApp, OpenFileMappingW, PAGE_READWRITE,
    UnmapViewOfFile,
};

pub const SHARED_FRAME_SLOTS: u32 = 2;
pub const SHARED_FRAME_SLOT_BYTES: usize = 16 * 1024 * 1024;

const GLOBAL_BYTES: usize = 64;
const SLOT_HEADER_BYTES: usize = 64;
const SLOT_STRIDE: usize = SLOT_HEADER_BYTES + SHARED_FRAME_SLOT_BYTES;
const MAPPING_BYTES: usize = GLOBAL_BYTES + SHARED_FRAME_SLOTS as usize * SLOT_STRIDE;
const MAGIC: u32 = 0x494D_4546; // "IMEF"
const VERSION: u32 = 1;

// Global header offsets.
const GLOBAL_MAGIC: usize = 0;
const GLOBAL_VERSION: usize = 4;
const GLOBAL_SLOTS: usize = 8;
const GLOBAL_SLOT_BYTES: usize = 12;
const GLOBAL_SLOT_STRIDE: usize = 16;
const GLOBAL_HEADER_BYTES: usize = 20;

// Per-slot header offsets.
const SLOT_SEQ: usize = 0;
const SLOT_WIDTH: usize = 8;
const SLOT_HEIGHT: usize = 12;
const SLOT_PAYLOAD_LEN: usize = 16;

static NEXT_MAPPING: AtomicU64 = AtomicU64::new(1);

fn wide_z(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn slot_base(slot: u32) -> Option<usize> {
    (slot < SHARED_FRAME_SLOTS).then(|| GLOBAL_BYTES + slot as usize * SLOT_STRIDE)
}

unsafe fn read_u32(base: *const u8, offset: usize) -> u32 {
    unsafe { ptr::read_volatile(base.add(offset) as *const u32) }
}

unsafe fn write_u32(base: *mut u8, offset: usize, value: u32) {
    unsafe { ptr::write_volatile(base.add(offset) as *mut u32, value) }
}

unsafe fn read_u64(base: *const u8, offset: usize) -> u64 {
    unsafe { ptr::read_volatile(base.add(offset) as *const u64) }
}

unsafe fn write_u64(base: *mut u8, offset: usize, value: u64) {
    unsafe { ptr::write_volatile(base.add(offset) as *mut u64, value) }
}

fn frame_len(width: u32, height: u32) -> Option<usize> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    let bytes = pixels.checked_mul(4)?;
    (width > 0 && height > 0 && bytes <= SHARED_FRAME_SLOT_BYTES).then_some(bytes)
}

/// Writer owned by one disposable `imee-ui-host` child process.
pub struct FrameWriter {
    name: String,
    mapping: HANDLE,
    view: *mut u8,
}

// The writer is created and used only on the renderer UI thread.
unsafe impl Send for FrameWriter {}

impl FrameWriter {
    pub fn create() -> std::io::Result<Self> {
        let pid = std::process::id();
        let serial = NEXT_MAPPING.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let name = format!("Local\\ImeeHostFrame-{pid}-{serial}-{stamp:x}");
        let wide_name = wide_z(&name);

        // The TSF DLL may run inside an AppContainer (for example Windows 11
        // SearchHost). Grant ALL APPLICATION PACKAGES access, matching the
        // existing engine/broker pipe ACL, while keeping owner/SYSTEM/Admin
        // access intact.
        let sddl = wide_z("D:(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;OW)(A;;FA;;;AC)");
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // The mapping is tens of MiB, well below 4 GiB, on both x86 and x64.
        let high = 0u32;
        let low = MAPPING_BYTES as u32;
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                &attributes,
                PAGE_READWRITE,
                high,
                low,
                wide_name.as_ptr(),
            )
        };
        let create_error = (mapping.is_null() || mapping == INVALID_HANDLE_VALUE)
            .then(std::io::Error::last_os_error);
        unsafe {
            LocalFree(descriptor as _);
        }
        if let Some(error) = create_error {
            return Err(error);
        }

        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, MAPPING_BYTES) };
        if view.Value.is_null() {
            let error = std::io::Error::last_os_error();
            unsafe {
                CloseHandle(mapping);
            }
            return Err(error);
        }
        let view = view.Value as *mut u8;
        unsafe {
            write_u32(view, GLOBAL_MAGIC, MAGIC);
            write_u32(view, GLOBAL_VERSION, VERSION);
            write_u32(view, GLOBAL_SLOTS, SHARED_FRAME_SLOTS);
            write_u32(view, GLOBAL_SLOT_BYTES, SHARED_FRAME_SLOT_BYTES as u32);
            write_u32(view, GLOBAL_SLOT_STRIDE, SLOT_STRIDE as u32);
            write_u32(view, GLOBAL_HEADER_BYTES, SLOT_HEADER_BYTES as u32);
            fence(Ordering::Release);
        }
        Ok(Self {
            name,
            mapping,
            view,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Publish one complete top-down 32-bpp DIB frame into a slot.
    pub fn write(
        &mut self,
        slot: u32,
        seq: u64,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> std::io::Result<()> {
        let base = slot_base(slot)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad slot"))?;
        let expected = frame_len(width, height)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad frame"))?;
        if seq == 0 || pixels.len() != expected {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "frame size mismatch",
            ));
        }
        unsafe {
            let slot_ptr = self.view.add(base);
            // Invalidate first so a concurrent reader cannot mistake a
            // partially overwritten header/data pair for a complete frame.
            write_u64(slot_ptr, SLOT_SEQ, 0);
            fence(Ordering::Release);
            write_u32(slot_ptr, SLOT_WIDTH, width);
            write_u32(slot_ptr, SLOT_HEIGHT, height);
            write_u64(slot_ptr, SLOT_PAYLOAD_LEN, expected as u64);
            ptr::copy_nonoverlapping(
                pixels.as_ptr(),
                slot_ptr.add(SLOT_HEADER_BYTES),
                expected,
            );
            fence(Ordering::Release);
            write_u64(slot_ptr, SLOT_SEQ, seq);
            fence(Ordering::Release);
        }
        Ok(())
    }
}

impl Drop for FrameWriter {
    fn drop(&mut self) {
        if !self.view.is_null() {
            unsafe {
                let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.view as *mut c_void,
                });
            }
            self.view = ptr::null_mut();
        }
        if !self.mapping.is_null() && self.mapping != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.mapping);
            }
            self.mapping = ptr::null_mut();
        }
    }
}

/// Reader owned by the TSF event thread. It maps the renderer's section once
/// per session and copies complete frames out before posting them to the UI
/// thread, so the TSF UI thread never blocks on renderer memory.
pub struct FrameReader {
    name: String,
    mapping: HANDLE,
    view: *mut u8,
}

unsafe impl Send for FrameReader {}

impl FrameReader {
    pub fn open(name: &str) -> std::io::Result<Self> {
        let wide = wide_z(name);
        // Prefer the standard API. AppContainer TSF hosts may require the
        // FromApp variants; try both so the same renderer works in desktop
        // and immersive hosts.
        let mut mapping = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, wide.as_ptr()) };
        if mapping.is_null() {
            mapping = unsafe { OpenFileMappingFromApp(FILE_MAP_READ, 0, wide.as_ptr()) };
        }
        if mapping.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let mut view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
        if view.Value.is_null() {
            view = unsafe { MapViewOfFileFromApp(mapping, FILE_MAP_READ, 0, 0) };
        }
        if view.Value.is_null() {
            let error = std::io::Error::last_os_error();
            unsafe {
                CloseHandle(mapping);
            }
            return Err(error);
        }
        let view_ptr = view.Value as *mut u8;
        let header = unsafe {
            (
                read_u32(view_ptr, GLOBAL_MAGIC),
                read_u32(view_ptr, GLOBAL_VERSION),
                read_u32(view_ptr, GLOBAL_SLOTS),
                read_u32(view_ptr, GLOBAL_SLOT_BYTES),
                read_u32(view_ptr, GLOBAL_SLOT_STRIDE),
                read_u32(view_ptr, GLOBAL_HEADER_BYTES),
            )
        };
        if header
            != (
                MAGIC,
                VERSION,
                SHARED_FRAME_SLOTS,
                SHARED_FRAME_SLOT_BYTES as u32,
                SLOT_STRIDE as u32,
                SLOT_HEADER_BYTES as u32,
            )
        {
            unsafe {
                let _ = UnmapViewOfFile(view);
                CloseHandle(mapping);
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "unsupported shared frame layout",
            ));
        }
        Ok(Self {
            name: name.to_string(),
            mapping,
            view: view_ptr,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn read(
        &mut self,
        slot: u32,
        seq: u64,
        width: u32,
        height: u32,
    ) -> Option<Vec<u8>> {
        if seq == 0 {
            return None;
        }
        let base = slot_base(slot)?;
        let expected = frame_len(width, height)?;
        unsafe {
            let slot_ptr = self.view.add(base);
            if read_u64(slot_ptr, SLOT_SEQ) != seq {
                return None;
            }
            if read_u32(slot_ptr, SLOT_WIDTH) != width
                || read_u32(slot_ptr, SLOT_HEIGHT) != height
                || read_u64(slot_ptr, SLOT_PAYLOAD_LEN) != expected as u64
            {
                return None;
            }
            fence(Ordering::Acquire);
            let mut pixels = vec![0u8; expected];
            ptr::copy_nonoverlapping(
                slot_ptr.add(SLOT_HEADER_BYTES),
                pixels.as_mut_ptr(),
                expected,
            );
            fence(Ordering::Acquire);
            // The writer invalidates the slot before reusing it. If the
            // sequence moved while we copied, discard this torn frame; a newer
            // event is already queued behind it.
            if read_u64(slot_ptr, SLOT_SEQ) != seq {
                return None;
            }
            Some(pixels)
        }
    }
}

impl Drop for FrameReader {
    fn drop(&mut self) {
        if !self.view.is_null() {
            unsafe {
                let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.view as *mut c_void,
                });
            }
            self.view = ptr::null_mut();
        }
        if !self.mapping.is_null() && self.mapping != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.mapping);
            }
            self.mapping = ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_frame_round_trip_and_sequence_guard() {
        let mut writer = FrameWriter::create().expect("mapping creates");
        let mut reader = FrameReader::open(writer.name()).expect("mapping opens");
        let pixels = vec![0x5au8; 8 * 6 * 4];
        writer
            .write(0, 7, 8, 6, &pixels)
            .expect("frame writes");
        assert_eq!(reader.read(0, 7, 8, 6).as_deref(), Some(pixels.as_slice()));
        assert!(reader.read(0, 8, 8, 6).is_none());
        assert!(reader.read(1, 7, 8, 6).is_none());

        let replacement = vec![0xa5u8; 4 * 3 * 4];
        writer
            .write(0, 9, 4, 3, &replacement)
            .expect("replacement writes");
        assert_eq!(
            reader.read(0, 9, 4, 3).as_deref(),
            Some(replacement.as_slice())
        );
        assert!(reader.read(0, 7, 8, 6).is_none());
        assert!(writer.write(2, 10, 1, 1, &[0; 4]).is_err());
        assert!(writer.write(0, 10, 1, 1, &[0; 3]).is_err());
    }
}
