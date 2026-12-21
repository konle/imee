//! Small bounded file log for the resident AI host. Never log selected text,
//! clipboard contents, prompts, API keys, or model responses.

use imee_core::ai_health::now_unix_ms;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());
const MAX_BYTES: u64 = 1024 * 1024;

pub fn init(logs_dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(logs_dir);
    let _ = LOG_PATH.set(logs_dir.join("ai-host.log"));
}

pub fn info(message: &str) {
    let Some(path) = LOG_PATH.get() else {
        return;
    };
    let Ok(_guard) = LOCK.lock() else {
        return;
    };
    if std::fs::metadata(path)
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(false)
    {
        let old = path.with_extension("log.old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(path, old);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "[ai-host:{}] {message}", now_unix_ms());
    }
}
