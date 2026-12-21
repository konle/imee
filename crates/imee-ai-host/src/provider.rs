//! Provider-neutral streaming chat. LM Studio local and remote official APIs
//! (DeepSeek etc.) both use OpenAI-compatible SSE behind one internal event stream.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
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
    pub content: MessageContent,
}

/// OpenAI-compatible message content: a plain string for ordinary text chat,
/// or an ordered array of text/image parts for vision-capable models.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MessageContent {
    Text(String),
    Parts(Vec<ContentPart>),
}

impl From<String> for MessageContent {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for MessageContent {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentPart {
    Text { text: String },
    ImageUrl { image_url: ImageUrl },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageUrl {
    pub url: String,
}

pub fn png_data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", BASE64.encode(png))
}

#[derive(Debug, PartialEq)]
pub enum ProviderEvent {
    Delta(String),
    /// Model-internal thinking streamed separately by reasoning models such
    /// as LM Studio's Gemma 4. Kept out of the user-visible answer; the panel
    /// only uses it to show that the model is still working.
    ReasoningDelta(String),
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

fn parse_openai_line(line: &str) -> Result<Option<ProviderEvent>, String> {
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
    if let Some(content) = value
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Ok(Some(ProviderEvent::Delta(content.to_string())));
    }
    if let Some(reasoning) = value
        .pointer("/choices/0/delta/reasoning_content")
        .or_else(|| value.pointer("/choices/0/delta/reasoning"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Ok(Some(ProviderEvent::ReasoningDelta(reasoning.to_string())));
    }
    Ok(None)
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
            if let Some(event) = parse_openai_line(text.trim_end_matches(['\r', '\n']))? {
                if tx.send(event).is_err() {
                    return Ok(());
                }
            }
        }
    }
    if !pending.is_empty() {
        let text = String::from_utf8_lossy(&pending);
        if let Some(event) = parse_openai_line(text.trim_end_matches(['\r', '\n']))? {
            let _ = tx.send(event);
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
            Some(ProviderEvent::Delta("world".into()))
        );
        assert_eq!(
            parse_openai_line(r#"data: {"choices":[{"delta":{"reasoning_content":"thinking"}}]}"#)
                .unwrap(),
            Some(ProviderEvent::ReasoningDelta("thinking".into()))
        );
        assert_eq!(
            parse_openai_line(r#"data: {"choices":[{"delta":{"role":"assistant"}}]}"#).unwrap(),
            None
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
    #[test]
    fn plain_text_message_keeps_string_content() {
        let message = ChatMessage {
            role: "user".into(),
            content: "你好".into(),
        };
        let wire = serde_json::to_value(&message).unwrap();
        assert_eq!(wire["content"], "你好");
    }
    #[test]
    fn vision_message_serializes_openai_content_parts() {
        let message = ChatMessage {
            role: "user".into(),
            content: MessageContent::Parts(vec![
                ContentPart::Text {
                    text: "识别图片里的文字".into(),
                },
                ContentPart::ImageUrl {
                    image_url: ImageUrl {
                        url: png_data_url(&[0x89, b'P', b'N', b'G']),
                    },
                },
            ]),
        };
        let wire = serde_json::to_value(&message).unwrap();
        assert_eq!(wire["content"][0]["type"], "text");
        assert_eq!(wire["content"][1]["type"], "image_url");
        assert_eq!(
            wire["content"][1]["image_url"]["url"],
            "data:image/png;base64,iVBORw=="
        );
    }
    #[test]
    fn stream_chat_sends_image_data_url_and_streams_result() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::mpsc;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut raw = Vec::new();
            let mut buffer = [0u8; 4096];
            let body_start;
            let content_length;
            loop {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0, "client closed before sending request body");
                raw.extend_from_slice(&buffer[..read]);
                if let Some(position) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    body_start = position + 4;
                    let headers = String::from_utf8_lossy(&raw[..position]);
                    content_length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .expect("Content-Length request header");
                    break;
                }
            }
            while raw.len() < body_start + content_length {
                let read = stream.read(&mut buffer).unwrap();
                assert!(read > 0, "client closed before completing request body");
                raw.extend_from_slice(&buffer[..read]);
            }
            let request_text = String::from_utf8(raw.clone()).unwrap();
            let body =
                String::from_utf8(raw[body_start..body_start + content_length].to_vec()).unwrap();
            let reply = "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"先观察图片\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"识别成功\"}}]}\n\ndata: [DONE]\n\n";
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                reply.len(),
                reply
            )
            .unwrap();
            stream.flush().unwrap();
            (request_text, body)
        });

        let mut settings = AiSettings::default();
        settings.provider = "lmstudio".into();
        settings.local_url = format!("http://{address}/v1");
        settings.local_model = "vision-test".into();
        let png = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: MessageContent::Parts(vec![
                ContentPart::Text {
                    text: "识别图片里的文字".into(),
                },
                ContentPart::ImageUrl {
                    image_url: ImageUrl {
                        url: png_data_url(&png),
                    },
                },
            ]),
        }];
        let paths = AppPaths::new(std::env::temp_dir().join("imee-ai-vision-provider-unit-test"));
        let (tx, rx) = mpsc::channel();
        let cancel = AtomicBool::new(false);
        stream_chat(&paths, &settings, &messages, &tx, &cancel);
        drop(tx);
        let events: Vec<_> = rx.into_iter().collect();
        assert_eq!(
            events[0],
            ProviderEvent::ReasoningDelta("先观察图片".into())
        );
        assert_eq!(events[1], ProviderEvent::Delta("识别成功".into()));
        assert_eq!(events[2], ProviderEvent::Done);
        assert_eq!(events.len(), 3);

        let (request_text, body) = server.join().unwrap();
        assert!(request_text.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
        let wire: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(wire["model"], "vision-test");
        assert_eq!(wire["stream"], true);
        assert_eq!(wire["messages"][0]["role"], "user");
        assert_eq!(wire["messages"][0]["content"][0]["type"], "text");
        assert_eq!(
            wire["messages"][0]["content"][0]["text"],
            "识别图片里的文字"
        );
        assert_eq!(wire["messages"][0]["content"][1]["type"], "image_url");
        assert_eq!(
            wire["messages"][0]["content"][1]["image_url"]["url"],
            png_data_url(&png)
        );
    }
}
