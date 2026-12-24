//! Unix domain socket implementation of the local IPC transport.

use crate::error::{ImeeError, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::io::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{Duration, Instant};

pub struct PipeEndpoint {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl PipeEndpoint {
    pub fn from_stream(stream: UnixStream) -> std::io::Result<Self> {
        let writer = stream.try_clone()?;
        Ok(Self {
            reader: BufReader::new(stream),
            writer,
        })
    }

    pub fn send<T: Serialize>(&mut self, value: &T) -> Result<()> {
        let mut body = serde_json::to_vec(value).map_err(|e| ImeeError::Ipc(e.to_string()))?;
        body.push(b'\n');
        self.writer
            .write_all(&body)
            .map_err(|e| ImeeError::Ipc(format!("写入本地套接字失败：{e}")))?;
        self.writer
            .flush()
            .map_err(|e| ImeeError::Ipc(format!("刷新本地套接字失败：{e}")))
    }

    pub fn recv<T: DeserializeOwned>(&mut self) -> Result<T> {
        let mut line = String::new();
        let n = self
            .reader
            .read_line(&mut line)
            .map_err(|e| ImeeError::Ipc(format!("读取本地套接字失败：{e}")))?;
        if n == 0 {
            return Err(ImeeError::Ipc("本地套接字已关闭连接。".into()));
        }
        serde_json::from_str(&line).map_err(|e| ImeeError::Ipc(format!("响应格式错误：{e}")))
    }

    pub fn request<Req: Serialize, Resp: DeserializeOwned>(
        &mut self,
        request: &Req,
    ) -> Result<Resp> {
        self.send(request)?;
        self.recv()
    }
}

/// Connect to a Unix domain socket path, retrying while it starts.
/// `timeout == 0` makes one attempt.
pub fn connect_pipe(name: &str, timeout: Duration) -> std::io::Result<PipeEndpoint> {
    let start = Instant::now();
    loop {
        match UnixStream::connect(name) {
            Ok(stream) => return PipeEndpoint::from_stream(stream),
            Err(e) => {
                let retryable = matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound
                        | std::io::ErrorKind::ConnectionRefused
                        | std::io::ErrorKind::Interrupted
                        | std::io::ErrorKind::WouldBlock
                );
                if !retryable || start.elapsed() >= timeout {
                    return Err(e);
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
}

/// A single listening Unix socket. `accept` blocks until one client connects.
pub struct PipeListener {
    name: String,
    listener: UnixListener,
}

impl PipeListener {
    pub fn bind(name: &str) -> std::io::Result<Self> {
        if let Some(parent) = Path::new(name).parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Remove a stale socket left by a crashed process. Refuse to delete
        // anything that is not a socket.
        if let Ok(meta) = std::fs::symlink_metadata(name) {
            use std::os::unix::fs::FileTypeExt;
            if !meta.file_type().is_socket() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("IPC path exists and is not a socket: {name}"),
                ));
            }
            std::fs::remove_file(name)?;
        }
        let listener = UnixListener::bind(name)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(name, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Self {
            name: name.to_string(),
            listener,
        })
    }

    pub fn accept(&mut self) -> std::io::Result<PipeEndpoint> {
        loop {
            match self.listener.accept() {
                Ok((stream, _addr)) => return PipeEndpoint::from_stream(stream),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for PipeListener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.name);
    }
}

/// Handle used by diagnostics/logging so callers can identify the connection.
pub fn endpoint_handle(endpoint: &PipeEndpoint) -> RawFd {
    endpoint.writer.as_raw_fd()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_socket_round_trip() {
        let dir = std::env::temp_dir().join(format!(
            "imee-ipc-unit-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let name = dir.join("engine.sock");
        let name_text = name.to_string_lossy().into_owned();
        let mut listener = PipeListener::bind(&name_text).unwrap();
        let client_name = name_text.clone();
        let client = std::thread::spawn(move || {
            let mut endpoint =
                connect_pipe(&client_name, Duration::from_secs(2)).expect("client connects");
            endpoint.send(&"ping".to_string()).unwrap();
            let reply: String = endpoint.recv().unwrap();
            assert_eq!(reply, "pong");
        });
        let mut server = listener.accept().unwrap();
        let request: String = server.recv().unwrap();
        assert_eq!(request, "ping");
        server.send(&"pong".to_string()).unwrap();
        client.join().unwrap();
        drop(listener);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
