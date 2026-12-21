//! Small synchronous named-pipe transport (newline-delimited JSON).
//!
//! Keeping librime in `imee-engine.exe` means crashes or heavy Lua state never
//! enter the applications hosting the TSF text service, and 32-bit hosts can
//! still use the 64-bit Rime runtime.

use crate::error::{ImeeError, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::ptr;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

pub struct PipeEndpoint {
    reader: BufReader<File>,
    writer: File,
}

impl PipeEndpoint {
    pub fn from_file(file: File) -> std::io::Result<Self> {
        let writer = file.try_clone()?;
        Ok(Self {
            reader: BufReader::new(file),
            writer,
        })
    }

    pub fn send<T: Serialize>(&mut self, value: &T) -> Result<()> {
        let mut body = serde_json::to_vec(value).map_err(|e| ImeeError::Ipc(e.to_string()))?;
        body.push(b'\n');
        self.writer
            .write_all(&body)
            .map_err(|e| ImeeError::Ipc(format!("写入引擎管道失败：{e}")))?;
        self.writer
            .flush()
            .map_err(|e| ImeeError::Ipc(format!("刷新引擎管道失败：{e}")))
    }

    pub fn recv<T: DeserializeOwned>(&mut self) -> Result<T> {
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| ImeeError::Ipc(format!("读取引擎管道失败：{e}")))?;
        if n == 0 {
            return Err(ImeeError::Ipc("引擎已关闭连接。".into()));
        }
        serde_json::from_str(&line).map_err(|e| ImeeError::Ipc(format!("引擎响应格式错误：{e}")))
    }

    pub fn request<Req: Serialize, Resp: DeserializeOwned>(
        &mut self,
        request: &Req,
    ) -> Result<Resp> {
        self.send(request)?;
        self.recv()
    }
}

fn wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Connect to the engine pipe, retrying while it starts. `timeout == 0` is one attempt.
pub fn connect_pipe(name: &str, timeout: Duration) -> std::io::Result<PipeEndpoint> {
    let start = Instant::now();
    loop {
        match OpenOptions::new().read(true).write(true).open(name) {
            Ok(file) => return PipeEndpoint::from_file(file),
            Err(e) => {
                let busy = e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32);
                let missing = e.raw_os_error() == Some(2);
                if (!busy && !missing) || start.elapsed() >= timeout {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

/// A single pending named-pipe instance. `accept` blocks until one client connects
/// and immediately prepares the next instance for the following client.
pub struct PipeListener {
    name: String,
    pending: RawHandle,
}

impl PipeListener {
    pub fn bind(name: &str) -> std::io::Result<Self> {
        let handle = create_instance(name)?;
        Ok(Self {
            name: name.to_string(),
            pending: handle,
        })
    }

    pub fn accept(&mut self) -> std::io::Result<PipeEndpoint> {
        let connected = unsafe { ConnectNamedPipe(self.pending, ptr::null_mut()) };
        if connected == 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_PIPE_CONNECTED as i32) {
                return Err(err);
            }
        }
        let current = self.pending;
        // Prepare the next listening instance before handing this connection off.
        // Pipe names permit many instances; clients queue while all are busy.
        self.pending = create_instance(&self.name)?;
        let file = unsafe { File::from_raw_handle(current as RawHandle) };
        PipeEndpoint::from_file(file)
    }
}

fn create_instance(name: &str) -> std::io::Result<RawHandle> {
    let wide = wide_z(name);
    // The TSF bridge also runs inside packaged hosts such as Windows 11
    // SearchHost (an AppContainer process). Its restricted token only gets
    // named-pipe access through ALL APPLICATION PACKAGES; grant that group
    // explicitly while keeping the owner, SYSTEM and Administrators ACLs.
    // The pipe carries only the newline-delimited Rime IPC protocol.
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
        lpSecurityDescriptor: descriptor.cast(),
        bInheritHandle: 0,
    };
    let handle = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            1024 * 1024,
            1024 * 1024,
            0,
            &attributes,
        )
    };
    let create_error = if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        Some(std::io::Error::last_os_error())
    } else {
        None
    };
    unsafe {
        LocalFree(descriptor as *mut std::ffi::c_void);
    }
    if let Some(error) = create_error {
        return Err(error);
    }
    Ok(handle as RawHandle)
}

impl Drop for PipeListener {
    fn drop(&mut self) {
        if !self.pending.is_null() {
            unsafe {
                DisconnectNamedPipe(self.pending as *mut c_void);
                drop(File::from_raw_handle(self.pending as RawHandle));
            }
            self.pending = ptr::null_mut();
        }
    }
}

/// Handle used by pipe endpoint readers so callers can log which side connected.
pub fn endpoint_handle(endpoint: &PipeEndpoint) -> isize {
    endpoint.writer.as_raw_handle() as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appcontainer_compatible_pipe_allows_owner_duplex_round_trip() {
        let name = format!(
            r"\\.\pipe\imee-ipc-unit-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        );
        let mut listener = PipeListener::bind(&name).expect("secured pipe listener binds");
        let client_name = name.clone();
        let client = std::thread::spawn(move || {
            let mut endpoint =
                connect_pipe(&client_name, Duration::from_secs(3)).expect("client connects");
            endpoint.send(&"ping".to_string()).unwrap();
            let reply: String = endpoint.recv().unwrap();
            assert_eq!(reply, "pong");
        });
        let mut server = listener.accept().expect("server accepts owner client");
        let request: String = server.recv().unwrap();
        assert_eq!(request, "ping");
        server.send(&"pong".to_string()).unwrap();
        client.join().unwrap();
    }
}
