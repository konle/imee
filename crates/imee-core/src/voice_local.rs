//! Configuration, official model acquisition and result types for Imee's
//! resident Rust speech worker (`imee-voice-worker.exe`, sherpa-onnx).
//! Inference and microphone capture live in that disposable worker, never in
//! the stable TSF bridge or Rime engine.

use crate::config::{AppPaths, Settings, VoiceSettings};
use crate::error::{ImeeError, IoContext, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SENSEVOICE_ASSET: &str =
    "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2";
pub const SENSEVOICE_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2";
pub const SENSEVOICE_BYTES: u64 = 163_002_883;
pub const SENSEVOICE_SHA256: &str =
    "7d1efa2138a65b0b488df37f8b89e3d91a60676e416f515b952358d83dfd347e";
pub const SENSEVOICE_FILES: &[&str] = &[
    "model.int8.onnx",
    "tokens.txt",
    "LICENSE",
    "README.md",
    ".imee-model.json",
];

/// Wanxiang / X-ASR 480 ms streaming Zipformer transducer, INT8, with
/// Chinese/English output and punctuation. The archive is hosted by the
/// official Wanxiang CNB release area; X-ASR upstream is Apache-2.0.
pub const STREAMING_ASSET: &str =
    "sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05.tar.bz2";
pub const STREAMING_URL: &str = "https://cnb.cool/amzxyz/rime-wanxiang/-/releases/download/model/sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05.tar.bz2";
pub const STREAMING_BYTES: u64 = 133_895_136;
pub const STREAMING_SHA256: &str =
    "fa5f63d618e5a01526e275a358bb7772e403f84808a4769fba52cffd8160bf74";
pub const STREAMING_UPSTREAM: &str = "https://github.com/Gilgamesh-J/X-ASR";

pub fn default_model_dir(paths: &AppPaths) -> PathBuf {
    paths.home.join("models").join("sense-voice-int8")
}

pub fn default_streaming_model_dir(paths: &AppPaths) -> PathBuf {
    paths.home.join("models").join("x-asr-streaming-int8")
}

pub fn streaming_model_dir(paths: &AppPaths, voice: &VoiceSettings) -> PathBuf {
    voice
        .streaming_model_dir
        .clone()
        .unwrap_or_else(|| default_streaming_model_dir(paths))
}

fn streaming_ready_in(dir: &Path) -> bool {
    [
        "encoder.int8.onnx",
        "decoder.onnx",
        "joiner.int8.onnx",
        "tokens.txt",
    ]
    .iter()
    .all(|name| dir.join(name).is_file())
}

fn sensevoice_ready_in(dir: &Path) -> bool {
    ["model.int8.onnx", "model.onnx"]
        .iter()
        .any(|name| dir.join(name).is_file())
        && dir.join("tokens.txt").is_file()
}

/// Resolve the actual backend. Auto prefers a ready streaming model; until it
/// is downloaded, an existing SenseVoice model keeps old installations working.
pub fn effective_engine(paths: &AppPaths, voice: &VoiceSettings) -> &'static str {
    match voice.engine.as_str() {
        "streaming" => "streaming",
        "sensevoice" => "sensevoice",
        _ if streaming_ready_in(&streaming_model_dir(paths, voice)) => "streaming",
        _ if sensevoice_ready_in(
            &voice
                .model_dir
                .clone()
                .unwrap_or_else(|| default_model_dir(paths)),
        ) =>
        {
            "sensevoice"
        }
        _ => "streaming",
    }
}

pub fn model_dir(paths: &AppPaths, voice: &VoiceSettings) -> PathBuf {
    if effective_engine(paths, voice) == "streaming" {
        streaming_model_dir(paths, voice)
    } else {
        voice
            .model_dir
            .clone()
            .unwrap_or_else(|| default_model_dir(paths))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VoiceModelStatus {
    pub ready: bool,
    pub engine: String,
    pub display_name: String,
    pub directory: PathBuf,
    pub model: Option<PathBuf>,
    pub tokens: Option<PathBuf>,
    pub message: String,
}

pub fn inspect_model(paths: &AppPaths, voice: &VoiceSettings) -> VoiceModelStatus {
    let directory = model_dir(paths, voice);
    let engine = effective_engine(paths, voice);
    if engine == "streaming" {
        let encoder = Some(directory.join("encoder.int8.onnx")).filter(|p| p.is_file());
        let tokens = Some(directory.join("tokens.txt")).filter(|p| p.is_file());
        let ready = streaming_ready_in(&directory);
        return VoiceModelStatus {
            ready,
            engine: engine.into(),
            display_name: "X-ASR 流式 Zipformer INT8".into(),
            model: encoder.clone(),
            tokens: tokens.clone(),
            message: if ready {
                format!(
                    "X-ASR 流式 Zipformer INT8 已就绪 · {}",
                    encoder.unwrap_or_default().display()
                )
            } else if directory.is_dir() {
                format!(
                    "{} 中缺少流式模型的 encoder.int8.onnx、decoder.onnx、joiner.int8.onnx 或 tokens.txt，请重新下载模型。",
                    directory.display()
                )
            } else {
                format!("尚未安装推荐的流式语音模型：{}", directory.display())
            },
            directory: directory.clone(),
        };
    }
    if !directory.is_dir() {
        return VoiceModelStatus {
            ready: false,
            engine: engine.into(),
            display_name: "SenseVoice Small INT8".into(),
            directory: directory.clone(),
            model: None,
            tokens: None,
            message: format!("尚未安装本地语音模型：{}", directory.display()),
        };
    }
    let model = ["model.int8.onnx", "model.onnx"]
        .iter()
        .map(|name| directory.join(name))
        .find(|p| p.is_file());
    let tokens = Some(directory.join("tokens.txt")).filter(|p| p.is_file());
    let ready = model.is_some() && tokens.is_some();
    VoiceModelStatus {
        ready,
        engine: engine.into(),
        display_name: "SenseVoice Small INT8".into(),
        directory: directory.clone(),
        model: model.clone(),
        tokens: tokens.clone(),
        message: if ready {
            format!(
                "SenseVoice Small INT8 已就绪 · {}",
                model.unwrap_or_default().display()
            )
        } else {
            format!(
                "{} 中缺少 model.int8.onnx 或 tokens.txt，请重新安装模型或选择正确目录。",
                directory.display()
            )
        },
    }
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn find_model_root(dir: &Path, depth: usize) -> Option<PathBuf> {
    let direct = ["model.int8.onnx", "model.onnx"]
        .iter()
        .any(|n| dir.join(n).is_file())
        && dir.join("tokens.txt").is_file();
    if direct {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    subdirs.sort();
    subdirs
        .into_iter()
        .find_map(|sub| find_model_root(&sub, depth - 1))
}

fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst).at(dst)?;
    for entry in std::fs::read_dir(src).at(src)?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type().at(&from)?.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to).at(&to)?;
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelInstallReport {
    pub directory: PathBuf,
    pub installed: bool,
    pub bytes: u64,
    pub sha256: String,
    pub source: String,
    #[serde(default)]
    pub engine: String,
}

/// Download the official sherpa-onnx SenseVoice INT8 archive, verify its exact
/// byte length and SHA-256, extract it to private staging, then copy the
/// validated model into Imee's own model directory. No Python is involved.
pub fn install_sensevoice_model(
    paths: &AppPaths,
    target: Option<&Path>,
) -> Result<ModelInstallReport> {
    let target = target
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_model_dir(paths));
    let mut voice = VoiceSettings::default();
    voice.engine = "sensevoice".into();
    voice.model_dir = Some(target.clone());
    let existing = inspect_model(paths, &voice);
    if existing.ready {
        return Ok(ModelInstallReport {
            directory: target,
            installed: false,
            bytes: SENSEVOICE_BYTES,
            sha256: SENSEVOICE_SHA256.into(),
            source: SENSEVOICE_URL.into(),
            engine: "sensevoice".into(),
        });
    }
    if target.is_dir() && std::fs::read_dir(&target).at(&target)?.next().is_some() {
        return Err(ImeeError::Other(format!(
            "模型目标目录 {} 非空但不完整；请清空该目录或选择新的空目录",
            target.display()
        )));
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("imee-sensevoice-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&tmp).at(&tmp)?;
    let _cleanup = Cleanup(tmp.clone());
    let archive = tmp.join("model.archive.tar.bz2");
    let extract = tmp.join("extract");
    std::fs::create_dir_all(&extract).at(&extract)?;
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    crate::upstream::run_download(curl, SENSEVOICE_URL, &archive, "1800")?;
    let bytes = std::fs::metadata(&archive).at(&archive)?.len();
    if bytes != SENSEVOICE_BYTES {
        return Err(ImeeError::Other(format!(
            "SenseVoice 官方模型包大小不符：期望 {SENSEVOICE_BYTES}，实际 {bytes}"
        )));
    }
    let digest = crate::upstream::sha256_file(&archive)?;
    if digest != SENSEVOICE_SHA256 {
        return Err(ImeeError::Other(format!(
            "SenseVoice 模型 SHA-256 校验失败：期望 {SENSEVOICE_SHA256}，实际 {digest}"
        )));
    }
    let tar = if cfg!(windows) { "tar.exe" } else { "tar" };
    let output = Command::new(tar)
        .arg("-xjf")
        .arg(&archive)
        .arg("-C")
        .arg(&extract)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| ImeeError::Other(format!("无法调用系统 tar 解包模型：{e}")))?;
    if !output.status.success() {
        return Err(ImeeError::Other(format!(
            "SenseVoice 模型解包失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let root = find_model_root(&extract, 2)
        .ok_or_else(|| ImeeError::Other("模型包内没有找到 model.int8.onnx 与 tokens.txt".into()))?;
    copy_tree(&root, &target)?;
    let manifest = serde_json::json!({
        "backend": "sherpa_onnx",
        "model": "sense-voice-small-int8",
        "asset": SENSEVOICE_ASSET,
        "bytes": SENSEVOICE_BYTES,
        "sha256": SENSEVOICE_SHA256,
        "source": SENSEVOICE_URL,
        "license": "see LICENSE extracted from official model archive"
    });
    let mp = target.join(".imee-model.json");
    std::fs::write(
        &mp,
        serde_json::to_string_pretty(&manifest).unwrap_or_default() + "\n",
    )
    .at(&mp)?;
    let check = inspect_model(paths, &voice);
    if !check.ready {
        return Err(ImeeError::Other(check.message));
    }
    Ok(ModelInstallReport {
        directory: target,
        installed: true,
        bytes,
        sha256: digest,
        source: SENSEVOICE_URL.into(),
        engine: "sensevoice".into(),
    })
}

fn find_streaming_root(dir: &Path, depth: usize) -> Option<PathBuf> {
    if streaming_ready_in(dir) {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .find_map(|d| find_streaming_root(&d, depth - 1))
}

/// Acquire the recommended Wanxiang / X-ASR streaming Zipformer INT8 model.
/// The exact archive is pinned by byte length and SHA-256. No model weights
/// are bundled with Imee; the user explicitly triggers this download.
pub fn install_streaming_model(
    paths: &AppPaths,
    target: Option<&Path>,
) -> Result<ModelInstallReport> {
    let target = target
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_streaming_model_dir(paths));
    if streaming_ready_in(&target) {
        return Ok(ModelInstallReport {
            directory: target,
            installed: false,
            bytes: STREAMING_BYTES,
            sha256: STREAMING_SHA256.into(),
            source: STREAMING_URL.into(),
            engine: "streaming".into(),
        });
    }
    if target.is_dir() && std::fs::read_dir(&target).at(&target)?.next().is_some() {
        return Err(ImeeError::Other(format!(
            "流式模型目标目录 {} 非空但不完整；请清空该目录或选择新的空目录",
            target.display()
        )));
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("imee-xasr-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&tmp).at(&tmp)?;
    let _cleanup = Cleanup(tmp.clone());
    let archive = tmp.join("model.archive.tar.bz2");
    let extract = tmp.join("extract");
    std::fs::create_dir_all(&extract).at(&extract)?;
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    crate::upstream::run_download(curl, STREAMING_URL, &archive, "1800")?;
    let bytes = std::fs::metadata(&archive).at(&archive)?.len();
    if bytes != STREAMING_BYTES {
        return Err(ImeeError::Other(format!(
            "流式语音模型包大小不符：期望 {STREAMING_BYTES}，实际 {bytes}"
        )));
    }
    let digest = crate::upstream::sha256_file(&archive)?;
    if digest != STREAMING_SHA256 {
        return Err(ImeeError::Other(format!(
            "流式语音模型 SHA-256 校验失败：期望 {STREAMING_SHA256}，实际 {digest}"
        )));
    }
    let tar = if cfg!(windows) { "tar.exe" } else { "tar" };
    let output = Command::new(tar)
        .arg("-xjf")
        .arg(&archive)
        .arg("-C")
        .arg(&extract)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| ImeeError::Other(format!("无法调用系统 tar 解包流式模型：{e}")))?;
    if !output.status.success() {
        return Err(ImeeError::Other(format!(
            "流式模型解包失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let root = find_streaming_root(&extract, 2).ok_or_else(|| {
        ImeeError::Other(
            "流式模型包内没有找到 encoder.int8.onnx、decoder.onnx、joiner.int8.onnx 与 tokens.txt"
                .into(),
        )
    })?;
    copy_tree(&root, &target)?;
    let manifest = serde_json::json!({
        "backend": "sherpa_onnx_online",
        "model": "x-asr-480ms-streaming-zipformer-zh-en-punct-int8-2026-06-05",
        "asset": STREAMING_ASSET,
        "bytes": STREAMING_BYTES,
        "sha256": STREAMING_SHA256,
        "source": STREAMING_URL,
        "upstream": STREAMING_UPSTREAM,
        "license": "Apache-2.0 (X-ASR upstream); archive README attributes files to Gilgamesh-J/X-ASR"
    });
    let mp = target.join(".imee-model.json");
    std::fs::write(
        &mp,
        serde_json::to_string_pretty(&manifest).unwrap_or_default() + "\n",
    )
    .at(&mp)?;
    if !streaming_ready_in(&target) {
        return Err(ImeeError::Other("流式模型安装后完整性检查失败".into()));
    }
    Ok(ModelInstallReport {
        directory: target,
        installed: true,
        bytes,
        sha256: digest,
        source: STREAMING_URL.into(),
        engine: "streaming".into(),
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VoiceWorkerReply {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub backend: Option<String>,
    #[serde(default)]
    pub model_load_ms: Option<f64>,
    #[serde(default)]
    pub capture_ms: Option<f64>,
    #[serde(default)]
    pub inference_ms: Option<f64>,
    #[serde(default)]
    pub total_ms: Option<f64>,
    #[serde(default)]
    pub audio_ms: Option<f64>,
    #[serde(default)]
    pub rtf: Option<f64>,
    #[serde(default)]
    pub speech_detected: Option<bool>,
    #[serde(default)]
    pub device: Option<String>,
    /// Set by `listen --commit`: whether the external router received a
    /// document-owner acknowledgement for the recognized final text.
    #[serde(default)]
    pub committed: Option<bool>,
    #[serde(default)]
    pub commit_status: Option<String>,
}

pub fn parse_worker_reply(stdout: &str) -> std::result::Result<VoiceWorkerReply, String> {
    let line = stdout
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .ok_or_else(|| {
            let detail = stdout.trim();
            if detail.is_empty() {
                "语音 worker 没有返回结果".to_string()
            } else {
                detail.chars().take(500).collect()
            }
        })?;
    let reply: VoiceWorkerReply =
        serde_json::from_str(line).map_err(|e| format!("语音 worker 返回格式无效：{e}"))?;
    if reply.ok {
        Ok(reply)
    } else {
        Err(reply
            .error
            .unwrap_or_else(|| "本地语音识别失败（worker 未提供原因）".into()))
    }
}

/// Settings are read in one place by the worker; callers can also use this
/// helper to summarize the persisted voice configuration.
pub fn voice_config(paths: &AppPaths) -> Settings {
    paths.load_settings().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_reply_requires_ok_and_extracts_final_json_line() {
        let good = parse_worker_reply(
            "diagnostic line\n{\"ok\":true,\"text\":\"本地语音\",\"inference_ms\":92.5}\n",
        )
        .unwrap();
        assert_eq!(good.text, "本地语音");
        assert_eq!(good.inference_ms, Some(92.5));
        let denied = parse_worker_reply("{\"ok\":false,\"error\":\"模型缺失\"}").unwrap_err();
        assert_eq!(denied, "模型缺失");
        assert!(parse_worker_reply("not json").is_err());
    }

    #[test]
    fn legacy_settings_default_to_local_voice_configuration() {
        let legacy: Settings = serde_json::from_str(r#"{"palette":"jade"}"#).unwrap();
        assert!(legacy.voice.enabled);
        assert_eq!(legacy.voice.language, "auto");
        assert!(legacy.voice.use_itn);
        assert_eq!(legacy.voice.num_threads, 4);
    }
    #[test]
    fn old_voice_settings_receive_safer_endpoint_defaults() {
        let old: Settings = serde_json::from_str(
            r#"{"voice":{"silence_ms":800,"max_seconds":20.0,"model_dir":"D:/old/sense-voice-int8"}}"#,
        )
        .unwrap();
        assert_eq!(old.voice.engine, "auto");
        assert_eq!(old.voice.soft_endpoint_ms, 650);
        assert_eq!(old.voice.endpoint_silence_ms, 1600);
        assert_eq!(old.voice.max_utterance_seconds, 120.0);
    }
    #[test]
    fn streaming_engine_is_detected_and_preferred_when_ready() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path());
        let model = dir.path().join("streaming");
        std::fs::create_dir_all(&model).unwrap();
        for name in [
            "encoder.int8.onnx",
            "decoder.onnx",
            "joiner.int8.onnx",
            "tokens.txt",
        ] {
            std::fs::write(model.join(name), b"qa").unwrap();
        }
        let mut voice = VoiceSettings::default();
        voice.streaming_model_dir = Some(model);
        assert_eq!(effective_engine(&paths, &voice), "streaming");
        let status = inspect_model(&paths, &voice);
        assert!(status.ready);
        assert_eq!(status.engine, "streaming");
        voice.engine = "sensevoice".into();
        assert_eq!(effective_engine(&paths, &voice), "sensevoice");
    }
}
