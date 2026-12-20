//! Provider-neutral streaming chat. LM Studio local and remote official APIs
//! (DeepSeek etc.) both use OpenAI-compatible SSE behind one internal event stream.

use imee_core::config::{AiSettings, AppPaths};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug)]
pub enum ProviderEvent {
    Delta(String),
    Done,
    Error(String),
}

fn endpoint(base: &str, suffix: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    if base.ends_with(suffix) {
        base.to_string()
    } else {
        format!("{base}{suffix}")
    }
}

fn http_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let detail = serde_json::from_str::<Value>(&body)
                .ok()
                .and_then(|v| {
                    v.pointer("/error/message")
                        .or_else(|| v.get("error"))
                        .and_then(|x| x.as_str())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| body.chars().take(240).collect());
            if code == 401 || code == 403 {
                format!("认证失败（HTTP {code}）：请检查 API Key 或模型权限。{detail}")
            } else if code == 404 {
                format!("接口或模型不存在（HTTP 404）：请检查 Base URL 与模型 ID。{detail}")
            } else if code == 429 {
                format!("供应商限流或余额不足（HTTP 429）：{detail}")
            } else {
                format!("供应商返回 HTTP {code}：{detail}")
            }
        }
        ureq::Error::Transport(t) => format!("无法连接 AI 供应商：{t}"),
    }
}

/// Blocking streaming call; run on a cancellable background thread.
pub fn stream_chat(
    paths: &AppPaths,
    settings: &AiSettings,
    messages: &[ChatMessage],
    tx: &Sender<ProviderEvent>,
    cancel: &AtomicBool,
) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(180))
        .build();
    let local = settings.provider == "lmstudio";
    let (url, model) = if local {
        (
            endpoint(&settings.local_url, "/chat/completions"),
            settings.local_model.trim(),
        )
    } else {
        (
            endpoint(&settings.remote_url, "/chat/completions"),
            settings.remote_model.trim(),
        )
    };
    if model.is_empty() {
        let _ = tx.send(ProviderEvent::Error(if local {
            "尚未填写 LM Studio 本地模型 ID。请在 Imee 设置 → AI 输入中填写已加载的模型。".into()
        } else {
            "尚未填写远程官方模型 ID。".into()
        }));
        return;
    }
    let key = if local {
        None
    } else {
        match imee_core::ai::load_ai_api_key(paths).filter(|k| !k.trim().is_empty()) {
            Some(k) => Some(k),
            None => {
                let _ = tx.send(ProviderEvent::Error(
                    "尚未保存远程供应商 API Key。请到 Imee 设置 → AI 输入中配置。".into(),
                ));
                return;
            }
        }
    };
    let body = json!({
        "model": model,
        "messages": messages,
        "stream": true,
        "temperature": settings.temperature,
        "max_tokens": settings.max_tokens
    });
    let mut request = agent.post(&url).set("Content-Type", "application/json");
    if let Some(key) = &key {
        request = request.set("Authorization", &format!("Bearer {key}"));
    }
    let result = match request.send_json(body) {
        Ok(resp) => read_sse(resp.into_reader(), tx, cancel),
        Err(e) => Err(http_error(e)),
    };
    match result {
        Ok(()) => {
            let _ = tx.send(ProviderEvent::Done);
        }
        Err(e) => {
            let _ = tx.send(ProviderEvent::Error(e));
        }
    }
}

fn parse_openai_line(line: &str) -> Result<Option<String>, String> {
    let Some(data) = line.trim().strip_prefix("data:") else {
        return Ok(None);
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Ok(None);
    }
    let value: Value =
        serde_json::from_str(data).map_err(|e| format!("AI 流式响应格式错误：{e}"))?;
    if let Some(error) = value.pointer("/error/message").and_then(Value::as_str) {
        return Err(format!("供应商错误：{error}"));
    }
    Ok(value
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string))
}

fn pump<R: Read>(
    mut reader: R,
    tx: &Sender<ProviderEvent>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut pending = Vec::<u8>::new();
    let mut buf = [0u8; 2048];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let n = match reader.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("读取 AI 流失败：{e}")),
        };
        if n == 0 {
            break;
        }
        pending.extend_from_slice(&buf[..n]);
        while let Some(pos) = pending.iter().position(|b| *b == b'\n') {
            let raw: Vec<u8> = pending.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&raw);
            if let Some(delta) = parse_openai_line(text.trim_end_matches(['\r', '\n']))? {
                if tx.send(ProviderEvent::Delta(delta)).is_err() {
                    return Ok(());
                }
            }
        }
    }
    if !pending.is_empty() {
        let text = String::from_utf8_lossy(&pending);
        if let Some(delta) = parse_openai_line(text.trim_end_matches(['\r', '\n']))? {
            let _ = tx.send(ProviderEvent::Delta(delta));
        }
    }
    Ok(())
}

fn read_sse<R: Read>(
    reader: R,
    tx: &Sender<ProviderEvent>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    pump(reader, tx, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_frames_are_normalized() {
        assert_eq!(
            parse_openai_line(r#"data: {"choices":[{"delta":{"content":"world"}}]}"#).unwrap(),
            Some("world".into())
        );
        assert_eq!(parse_openai_line("data: [DONE]").unwrap(), None);
        assert!(parse_openai_line(r#"data: {"error":{"message":"model not found"}}"#).is_err());
    }
    #[test]
    fn endpoints_are_stable() {
        assert_eq!(
            endpoint("http://127.0.0.1:11434/v1/", "/chat/completions"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        assert_eq!(
            endpoint("https://api.deepseek.com", "/chat/completions"),
            "https://api.deepseek.com/chat/completions"
        );
    }
}
