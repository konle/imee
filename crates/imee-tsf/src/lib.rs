//! Imee TSF text service (imee_tsf.dll).
//!
//! A native Windows Text Services Framework input processor. The in-process
//! shim keeps only TSF observations and event forwarding: linguistic work
//! lives in `imee-engine.exe`, and every candidate/menu pixel is owned by the
//! hot-swappable `imee-ui-host.exe` renderer.

mod commit_sink;
mod keys;
mod langbar;
mod native_ui;
mod presenter;
mod render_client;
mod service;

use service::{Factory, TextService};
use std::ffi::c_void;
use windows::Win32::Foundation::S_FALSE;
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::UI::TextServices::{ITfTextInputProcessor, ITfTextInputProcessorEx};
use windows::core::{GUID, HRESULT, Interface};

/// {8E4B1F3A-2D76-4C9B-A7E1-5F0C3D8B6A21}
pub const CLSID_TEXT_SERVICE: GUID = GUID {
    data1: 0x8E4B1F3A,
    data2: 0x2D76,
    data3: 0x4C9B,
    data4: [0xA7, 0xE1, 0x5F, 0x0C, 0x3D, 0x8B, 0x6A, 0x21],
};

/// {D1C6B52E-9C4A-4D77-8F0D-9C4E7A2B1F63}
pub const GUID_PROFILE: GUID = GUID {
    data1: 0xD1C6B52E,
    data2: 0x9C4A,
    data3: 0x4D77,
    data4: [0x8F, 0x0D, 0x9C, 0x4E, 0x7A, 0x2B, 0x1F, 0x63],
};

const CLASS_E_CLASSNOTAVAILABLE: HRESULT = HRESULT(0x80040111u32 as i32);
const E_INVALIDARG: HRESULT = HRESULT(0x80070057u32 as i32);

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_INVALIDARG;
    }
    unsafe {
        *ppv = std::ptr::null_mut();
        if *rclsid != CLSID_TEXT_SERVICE {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(riid, ppv)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    // Pinning the DLL inside each host until that host exits is intentional:
    // it is tiny, holds no Rime state, and avoids unloading while TSF still
    // caches sink pointers or a popup window class.
    S_FALSE
}

/// Called by regsvr32 as a convenience; equivalent to `imee-cli register-tsf`.
#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    match imee_core::tsf_install::register_inproc() {
        Ok(()) => HRESULT(0),
        Err(_) => HRESULT(0x80004005u32 as i32),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    match imee_core::tsf_install::unregister_inproc() {
        Ok(()) => HRESULT(0),
        Err(_) => HRESULT(0x80004005u32 as i32),
    }
}

// Keep the compiler checking that the COM object exposes both required bases.
#[allow(dead_code)]
fn _assert_interfaces() {
    fn assert_interface<T: Interface>() {}
    assert_interface::<ITfTextInputProcessorEx>();
    assert_interface::<ITfTextInputProcessor>();
    let _ = TextService::new;
}
