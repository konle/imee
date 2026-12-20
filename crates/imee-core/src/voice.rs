//! Offline dictation using the Windows Speech Recognizer already installed in
//! the OS. Audio is consumed directly by SAPI; this module never opens a socket
//! and never uploads audio or text. The PowerShell child exists only as a thin
//! System.Speech adapter (the .NET assembly is not present in every Rust build).

use crate::error::{ImeeError, Result};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const RECOGNIZER_CULTURE: &str = "zh-CN";

fn utf16_base64(script: &str) -> String {
    let bytes: Vec<u8> = script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn sapi_script(timeout_secs: u32) -> String {
    format!(
        r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Speech
$culture = [System.Globalization.CultureInfo]::GetCultureInfo('{RECOGNIZER_CULTURE}')
$engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine($culture)
try {{
    $engine.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
    $engine.SetInputToDefaultAudioDevice()
    $result = $engine.Recognize([TimeSpan]::FromSeconds({timeout_secs}))
    if ($null -eq $result -or [string]::IsNullOrWhiteSpace($result.Text)) {{ exit 3 }}
    Write-Output $result.Text
}} finally {{ $engine.Dispose() }}"#
    )
}

/// Check that the offline zh-CN recognizer and dictation grammar can load.
/// This does not open the microphone.
pub fn recognizer_status() -> Result<String> {
    let script = r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Speech
$engine = New-Object System.Speech.Recognition.SpeechRecognitionEngine([System.Globalization.CultureInfo]::GetCultureInfo('zh-CN'))
try {
    $engine.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
    Write-Output ($engine.RecognizerInfo.Name + ' | ' + $engine.RecognizerInfo.Culture + ' | ' + $engine.RecognizerInfo.Description)
} finally { $engine.Dispose() }"#;
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-EncodedCommand",
            &utf16_base64(script),
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| ImeeError::Other(format!("无法启动 Windows 离线语音适配器：{e}")))?;
    if !output.status.success() {
        return Err(ImeeError::Other(format!(
            "Windows 离线中文语音识别器不可用：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Capture and transcribe one utterance locally. No network API is used.
pub fn recognize_once(timeout_secs: u32) -> Result<String> {
    let timeout = timeout_secs.clamp(3, 30);
    run_adapter(&sapi_script(timeout), timeout as u64 + 8)
}

/// Transcribe an existing PCM WAV entirely offline. This also enables
/// repeatable acceptance tests without recording a physical microphone.
pub fn transcribe_wave(path: &std::path::Path, timeout_secs: u32) -> Result<String> {
    if !path.is_file() {
        return Err(ImeeError::Other(format!(
            "音频文件不存在：{}",
            path.display()
        )));
    }
    let timeout = timeout_secs.clamp(3, 30);
    let escaped = path.to_string_lossy().replace('\'', "''");
    let script = sapi_script(timeout).replace(
        "$engine.SetInputToDefaultAudioDevice()",
        &format!("$engine.SetInputToWaveFile('{escaped}')"),
    );
    run_adapter(&script, timeout as u64 + 8)
}

fn run_adapter(script: &str, wall_timeout_secs: u64) -> Result<String> {
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-EncodedCommand",
            &utf16_base64(script),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| ImeeError::Other(format!("无法启动离线语音识别：{e}")))?;
    let start = Instant::now();
    loop {
        if let Some(_) = child
            .try_wait()
            .map_err(|e| ImeeError::Other(e.to_string()))?
        {
            break;
        }
        if start.elapsed() > Duration::from_secs(wall_timeout_secs) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ImeeError::Other(
                "离线语音识别超时，请检查麦克风权限。".into(),
            ));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    let output = child
        .wait_with_output()
        .map_err(|e| ImeeError::Other(e.to_string()))?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() && !text.is_empty() {
        return Ok(text);
    }
    let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(ImeeError::Other(if err.is_empty() {
        "没有识别到语音，或未检测到可用麦克风。".into()
    } else {
        format!("离线语音识别失败：{err}")
    }))
}

pub fn encoded_script_for_test(timeout: u32) -> String {
    utf16_base64(&sapi_script(timeout))
}
