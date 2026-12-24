//! Small synchronous local IPC transport (newline-delimited JSON).
//!
//! Windows uses named pipes; macOS/Linux use Unix domain sockets. Keeping
//! librime in `imee-engine.exe` means crashes or heavy Lua state never enter
//! the applications hosting an input method front-end, and 32-bit hosts can
//! still talk to the 64-bit Rime runtime.

#[cfg(windows)]
#[path = "ipc_windows.rs"]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
#[path = "ipc_unix.rs"]
mod unix;
#[cfg(unix)]
pub use unix::*;
