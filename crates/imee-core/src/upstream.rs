//! Official Wanxiang release discovery and managed, checksum-verified installs.
//!
//! This module never downloads from an arbitrary URL supplied by a user. Only
//! GitHub release assets in the official `amzxyz/rime-wanxiang` and
//! `amzxyz/RIME-LMDG` repositories are accepted.

use crate::error::{ImeeError, IoContext, Result};
use crate::github_auth::{GithubAuthStatus, normalize_pat};
use crate::workspace::inspect_source;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const UPSTREAM_REPO: &str = "amzxyz/rime-wanxiang";
pub const GRAMMAR_REPO: &str = "amzxyz/RIME-LMDG";
pub const MANIFEST_NAME: &str = ".imee-wanxiang.json";
const RELEASE_URL: &str = "https://github.com/amzxyz/rime-wanxiang/releases/download/";
/// RIME-LMDG redirects/migrated to rime-wanxiang-data; both are official.
const GRAMMAR_URLS: &[&str] = &[
    "https://github.com/amzxyz/RIME-LMDG/releases/download/",
    "https://github.com/amzxyz/rime-wanxiang-data/releases/download/",
];
const GITHUB_API_PREFIX: &str = "https://api.github.com/";
const GITHUB_RATE_LIMIT_URL: &str = "https://api.github.com/rate_limit";
const CURL_STATUS_MARKER: &str = "\n__IMEE_CURL_STATUS__:";
const CURL_STATUS_FORMAT: &str = "\n__IMEE_CURL_STATUS__:%{http_code}";
/// Windows' Schannel otherwise fails a TLS handshake with
/// CRYPT_E_REVOCATION_OFFLINE (curl 35) when it cannot reach a CRL/OCSP
/// responder — common on corporate networks and for GitHub's release-asset
/// storage host. Best-effort still checks revocation when it is reachable;
/// only an offline revocation lookup is allowed to continue. Certificate-chain
/// validation remains enabled.
#[cfg(windows)]
const CURL_TLS_REVOCATION_ARGS: &[&str] = &["--ssl-revoke-best-effort"];
#[cfg(not(windows))]
const CURL_TLS_REVOCATION_ARGS: &[&str] = &[];

#[derive(Clone, Copy, Debug)]
pub struct EditionInfo {
    pub id: &'static str,
    pub asset: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
}

/// The twelve official Windows configurations currently published by upstream.
pub const EDITIONS: &[EditionInfo] = &[
    EditionInfo {
        id: "zrm-fuzhu",
        asset: "rime-wanxiang-zrm-fuzhu.zip",
        label: "万象 Pro · 自然码辅助码包",
        detail: "自然码辅助码（Pro 常用选择）；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "flypy-fuzhu",
        asset: "rime-wanxiang-flypy-fuzhu.zip",
        label: "万象 Pro · 小鹤辅助码包",
        detail: "小鹤辅助码；官方完整包不会自动设置基础双拼，请将下方方案选为小鹤双拼",
    },
    EditionInfo {
        id: "wx-fuzhu",
        asset: "rime-wanxiang-wx-fuzhu.zip",
        label: "万象 Pro · 万象辅助码包",
        detail: "万象辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "shouyou-fuzhu",
        asset: "rime-wanxiang-shouyou-fuzhu.zip",
        label: "万象 Pro · 首右辅助码包",
        detail: "首右辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "shyplus-fuzhu",
        asset: "rime-wanxiang-shyplus-fuzhu.zip",
        label: "万象 Pro · 首右+辅助码包",
        detail: "首右增强辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "tiger-fuzhu",
        asset: "rime-wanxiang-tiger-fuzhu.zip",
        label: "万象 Pro · 虎码首末辅助码包",
        detail: "虎码首末辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "moqi-fuzhu",
        asset: "rime-wanxiang-moqi-fuzhu.zip",
        label: "万象 Pro · 墨奇辅助码包",
        detail: "墨奇辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "wubi-fuzhu",
        asset: "rime-wanxiang-wubi-fuzhu.zip",
        label: "万象 Pro · 五笔前2辅助码包",
        detail: "五笔前二字辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "hanxin-fuzhu",
        asset: "rime-wanxiang-hanxin-fuzhu.zip",
        label: "万象 Pro · 汉心辅助码包",
        detail: "汉心辅助码；基础双拼方案由下方单独选择",
    },
    EditionInfo {
        id: "base",
        asset: "rime-wanxiang-base.zip",
        label: "万象标准版 Base",
        detail: "完整带调万象词库；纯全拼或纯双拼",
    },
    EditionInfo {
        id: "lite",
        asset: "rime-wanxiang-lite.zip",
        label: "万象轻量版 Lite",
        detail: "无声调词库，精简部分 Lua 功能",
    },
    EditionInfo {
        id: "pure",
        asset: "rime-wanxiang-pure.zip",
        label: "万象精简版 Pure",
        detail: "最小词库，低版本环境兼容",
    },
];

pub fn edition(id: &str) -> Option<EditionInfo> {
    EDITIONS.iter().copied().find(|e| e.id == id)
}

/// Names recognised by upstream's `set_input_types.lua` algebra patcher.
/// The package asset chooses the auxiliary-code dictionary; this choice is
/// independent and selects the base full-pinyin/double-pinyin mapping.
pub const INPUT_SCHEMES: &[&str] = &[
    "小鹤双拼",
    "自然码",
    "全拼",
    "微软双拼",
    "搜狗双拼",
    "智能ABC",
    "紫光双拼",
    "拼音加加",
    "国标双拼",
    "乱序17",
    "蓝天双拼",
    "首道双拼",
    "大牛双拼",
    "万象双拼",
    "自然龙",
    "汉心龙",
];

/// The upstream Pro archives all ship with the natural-code (自然码) base
/// algebra by default, including `flypy-fuzhu` (which names the auxiliary
/// code set). For the named flypy package we preselect 小鹤双拼 in the UI;
/// it is still written explicitly to the user's `.custom.yaml` configuration.
pub fn suggested_scheme(edition_id: &str) -> &'static str {
    match edition_id {
        "flypy-fuzhu" => "小鹤双拼",
        _ => "自然码",
    }
}

pub fn default_managed_dir(home: &Path) -> PathBuf {
    home.join("wanxiang")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemoteAsset {
    pub name: String,
    pub size: u64,
    pub digest: Option<String>,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpstreamRelease {
    pub repo: String,
    pub tag: String,
    pub published_at: String,
    pub page_url: String,
    pub assets: Vec<RemoteAsset>,
    pub grammar_tag: String,
    pub grammar: RemoteAsset,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManagedInstall {
    pub version: u32,
    pub repo: String,
    pub edition: String,
    pub release_tag: String,
    pub published_at: String,
    pub asset_name: String,
    pub asset_digest: Option<String>,
    pub installed_at_unix: u64,
    pub grammar_tag: String,
    pub grammar_name: String,
    pub grammar_digest: Option<String>,
    pub grammar_size: u64,
    /// Base pinyin/double-pinyin mapping written to root *.custom.yaml files.
    /// Older 0.1.9 manifests lack this field and default to None.
    #[serde(default)]
    pub scheme: Option<String>,
    /// SHA-256 of each upstream file at the time it was installed. A file whose
    /// current digest differs is user-modified and is preserved on update.
    pub file_digests: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub installed: ManagedInstall,
    pub latest: UpstreamRelease,
    pub update_available: bool,
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstallReport {
    pub target: PathBuf,
    pub release_tag: String,
    pub edition: String,
    pub scheme: String,
    pub release_downloaded: bool,
    pub grammar_downloaded: bool,
    pub files_installed: usize,
    pub files_unchanged: usize,
    pub user_modified_preserved: Vec<String>,
    pub grammar_path: PathBuf,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Debug)]
struct ApiReply {
    status: u16,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

impl ApiReply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    fn header_u64(&self, name: &str) -> Option<u64> {
        self.header(name)?.trim().parse().ok()
    }

    fn github_message(&self) -> Option<String> {
        let value: serde_json::Value = serde_json::from_slice(self.body.trim_ascii()).ok()?;
        let raw = value.get("message")?.as_str()?;
        let cleaned: String = raw
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(180)
            .collect();
        let cleaned = cleaned.trim();
        (!cleaned.is_empty()).then(|| cleaned.to_string())
    }
}

fn split_header_end(raw: &[u8]) -> Option<(&[u8], &[u8])> {
    let crlf = raw.windows(4).position(|w| w == b"\r\n\r\n");
    let lf = raw.windows(2).position(|w| w == b"\n\n");
    match (crlf, lf) {
        (Some(a), Some(b)) if a <= b => Some((&raw[..a], &raw[a + 4..])),
        (Some(_), Some(b)) => Some((&raw[..b], &raw[b + 2..])),
        (Some(a), None) => Some((&raw[..a], &raw[a + 4..])),
        (None, Some(b)) => Some((&raw[..b], &raw[b + 2..])),
        (None, None) => None,
    }
}

/// Parse curl's `--dump-header -` output plus its final write-out status.
/// Keeping headers separate from the body lets us classify anonymous vs PAT
/// rate limits and read the reset window without logging any request headers.
fn parse_api_reply(raw: &[u8]) -> Result<ApiReply> {
    let marker = CURL_STATUS_MARKER.as_bytes();
    let marker_at = raw
        .windows(marker.len())
        .rposition(|window| window == marker)
        .ok_or_else(|| ImeeError::Other("GitHub 响应缺少 HTTP 状态信息".into()))?;
    let status_text = std::str::from_utf8(&raw[marker_at + marker.len()..])
        .map_err(|_| ImeeError::Other("GitHub 响应状态不是有效文本".into()))?;
    let status_digits: String = status_text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let writeout_status = status_digits
        .parse::<u16>()
        .map_err(|_| ImeeError::Other("GitHub 响应状态码无效".into()))?;
    let mut rest = &raw[..marker_at];
    let mut headers = BTreeMap::new();
    let mut header_status = None;
    while rest.starts_with(b"HTTP/") {
        let (head, after) = split_header_end(rest)
            .ok_or_else(|| ImeeError::Other("GitHub HTTP 响应头不完整".into()))?;
        let text = String::from_utf8_lossy(head);
        let mut lines = text.lines();
        let status_line = lines.next().unwrap_or_default();
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse::<u16>().ok())
            .ok_or_else(|| ImeeError::Other("GitHub HTTP 响应状态行无效".into()))?;
        header_status = Some(status);
        headers.clear();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
            }
        }
        rest = after;
    }
    // A proxy CONNECT response, if ever emitted by curl, precedes the real API
    // headers; header_status therefore comes from the final HTTP block.
    Ok(ApiReply {
        status: header_status.unwrap_or(writeout_status),
        headers,
        body: rest.to_vec(),
    })
}

fn redact_for_display(text: &str, token: Option<&str>) -> String {
    match token {
        Some(secret) if !secret.is_empty() => text.replace(secret, "[令牌已隐藏]"),
        _ => text.to_string(),
    }
}

fn curl_auth_config(token: &str) -> Result<Vec<u8>> {
    let token = normalize_pat(token)?;
    // The caller only passes validated ASCII token characters, so this quoted
    // curl config entry cannot be escaped. It is delivered over stdin and never
    // appears in argv, environment variables, or logs.
    Ok(format!("header = \"Authorization: Bearer {token}\"\n").into_bytes())
}

/// Low-level curl transport. Production callers go through `github_get`, which
/// pins the destination to api.github.com before any credential is attached.
fn curl_get(url: &str, token: Option<&str>) -> Result<ApiReply> {
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let auth_config = token.map(curl_auth_config).transpose()?;
    let mut command = Command::new(curl);
    command.args(CURL_TLS_REVOCATION_ARGS);
    command.args([
        "-sS",
        "--connect-timeout",
        "15",
        "--max-time",
        "40",
        "--noproxy",
        "127.0.0.1,localhost,::1",
        "-A",
        concat!("Imee-IME/", env!("CARGO_PKG_VERSION")),
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "X-GitHub-Api-Version: 2022-11-28",
        "-D",
        "-",
        "--write-out",
        CURL_STATUS_FORMAT,
    ]);
    if auth_config.is_some() {
        // Deliberately do not follow redirects on authenticated API calls: the
        // bearer token is only allowed to reach the fixed api.github.com URL.
        command.args(["--config", "-"]).stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    command
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| ImeeError::Other(format!("无法启动 curl 检查官方版本：{e}")))?;
    if let Some(mut config) = auth_config {
        let write_result = match child.stdin.take() {
            Some(mut stdin) => {
                let result = stdin.write_all(&config);
                // Best-effort scrub of our in-memory copy after curl consumed it.
                config.fill(0);
                drop(stdin);
                result
            }
            None => Err(std::io::Error::other("curl stdin 不可用")),
        };
        if let Err(e) = write_result {
            let _ = child.wait();
            return Err(ImeeError::Other(format!(
                "无法把 GitHub 令牌安全传给 curl：{e}"
            )));
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| ImeeError::Other(format!("等待 curl 检查官方版本失败：{e}")))?;
    if !out.status.success() {
        let reason = redact_for_display(String::from_utf8_lossy(&out.stderr).trim(), token);
        return Err(ImeeError::Other(format!(
            "检查 GitHub 官方 API 失败（网络不可达或 curl 出错）：{reason}"
        )));
    }
    parse_api_reply(&out.stdout)
}

fn next_github_url(location: &str) -> Result<String> {
    let location = location.trim();
    if location.starts_with(GITHUB_API_PREFIX) {
        return Ok(location.to_string());
    }
    // GitHub also emits repository-ID redirects as an official API path. Only
    // a single-slash same-origin path is accepted; `//host` and absolute URLs
    // for any other host are rejected before a bearer token can be attached.
    if location.starts_with('/') && !location.starts_with("//") {
        return Ok(format!("https://api.github.com{location}"));
    }
    Err(ImeeError::Other(
        "GitHub API 重定向到了非 https://api.github.com 地址，为确保令牌安全已停止请求".into(),
    ))
}

/// Send a GitHub REST API request. Redirects are followed manually (GitHub
/// canonicalizes RIME-LMDG to a repository-ID URL) and every hop is pinned to
/// https://api.github.com before the PAT can be attached.
fn github_get(url: &str, token: Option<&str>) -> Result<ApiReply> {
    if !url.starts_with(GITHUB_API_PREFIX) {
        return Err(ImeeError::Other(
            "已拒绝：GitHub 令牌和 API 请求只能发送到 https://api.github.com".into(),
        ));
    }
    let mut current = url.to_string();
    for hop in 0..=3 {
        let reply = curl_get(&current, token)?;
        if !matches!(reply.status, 301 | 302 | 303 | 307 | 308) {
            return Ok(reply);
        }
        let Some(location) = reply.header("location") else {
            return Ok(reply);
        };
        if hop == 3 {
            return Err(ImeeError::Other(
                "GitHub API 重定向次数过多，已停止请求；未更改任何本地文件".into(),
            ));
        }
        current = next_github_url(location)?;
    }
    unreachable!("bounded redirect loop always returns")
}

fn format_wait(reset_unix: u64, now_unix: u64) -> String {
    let seconds = reset_unix.saturating_sub(now_unix);
    if seconds == 0 {
        "配额即将重置".into()
    } else if seconds < 60 {
        format!("约 {seconds} 秒后重置")
    } else if seconds < 3600 {
        format!("约 {} 分钟后重置", seconds.div_ceil(60))
    } else {
        let hours = seconds / 3600;
        let minutes = (seconds % 3600).div_ceil(60);
        if minutes == 0 {
            format!("约 {hours} 小时后重置")
        } else {
            format!("约 {hours} 小时 {minutes} 分钟后重置")
        }
    }
}

#[derive(Clone, Copy)]
struct RateSnapshot {
    limit: u64,
    reset_unix: u64,
}

fn rate_snapshot(reply: &ApiReply) -> Option<RateSnapshot> {
    Some(RateSnapshot {
        limit: reply.header_u64("x-ratelimit-limit")?,
        reset_unix: reply.header_u64("x-ratelimit-reset")?,
    })
}

fn github_failure(action: &str, reply: &ApiReply, token_sent: bool, now_unix: u64) -> ImeeError {
    let status = reply.status;
    let message = reply.github_message().unwrap_or_default();
    let lower = message.to_ascii_lowercase();
    let remaining_zero = reply.header_u64("x-ratelimit-remaining") == Some(0);
    let retry_after = reply.header_u64("retry-after");
    let rate_related = status == 429
        || (status == 403
            && (remaining_zero
                || retry_after.is_some()
                || lower.contains("rate limit")
                || lower.contains("secondary rate")
                || lower.contains("abuse detection")));
    let detail = if message.is_empty() {
        String::new()
    } else {
        format!(" GitHub 返回：{message}")
    };

    let text = if rate_related && token_sent {
        let snapshot = rate_snapshot(reply);
        let retry = retry_after
            .map(|s| format!("约 {s} 秒后可重试"))
            .or_else(|| snapshot.map(|r| format_wait(r.reset_unix, now_unix)))
            .unwrap_or_else(|| "请稍后重试".into());
        if remaining_zero {
            format!(
                "{action}失败：GitHub 已确认 PAT 身份，但令牌的 API 配额已用尽（HTTP {status}，剩余 0/{}，{retry}）。请等待配额重置后重试；Imee 不会自动降级为匿名请求。",
                snapshot.map(|r| r.limit).unwrap_or(0)
            )
        } else {
            format!(
                "{action}失败：GitHub 已确认 PAT 身份，但触发了次级限流或滥用防护（HTTP {status}，{retry}）。请稍后重试；Imee 不会自动降级为匿名请求。"
            )
        }
    } else if rate_related {
        let snapshot = rate_snapshot(reply);
        let retry = retry_after
            .map(|s| format!("约 {s} 秒后可重试"))
            .or_else(|| snapshot.map(|r| format_wait(r.reset_unix, now_unix)))
            .unwrap_or_else(|| "请稍后重试".into());
        format!(
            "{action}失败：GitHub API 匿名配额已受限（HTTP {status}，剩余 0/{}，{retry}）。请在「万象词库 → GitHub 访问令牌」保存 Personal Access Token：认证请求使用令牌自己的配额（通常 5000 次/小时），不占公司共享出口 IP 的匿名 60 次/小时。",
            snapshot.map(|r| r.limit).unwrap_or(60)
        )
    } else if status == 401 {
        if token_sent {
            format!(
                "{action}失败：GitHub 令牌鉴权失败（HTTP 401）：令牌无效、已过期或已撤销。请在「万象词库 → GitHub 访问令牌」重新保存有效的 PAT；Imee 不会在令牌失败时自动降级为匿名请求。"
            )
        } else {
            format!(
                "{action}失败：GitHub API 返回 HTTP 401。请检查系统时间、代理设置或配置 GitHub 访问令牌后重试。{detail}"
            )
        }
    } else if token_sent {
        format!(
            "{action}失败：GitHub 拒绝了已认证请求（HTTP {status}，已使用 PAT 鉴权）。请确认令牌可读取公开仓库 Releases：Fine-grained PAT 应允许读取 amzxyz/rime-wanxiang 与 amzxyz/RIME-LMDG（Public repositories 只读即可），经典 PAT 可保持无 scope。{detail}"
        )
    } else {
        format!("{action}失败：GitHub API 返回 HTTP {status}（匿名访问）。{detail}")
    };
    ImeeError::Other(text)
}

fn api(url: &str, token: Option<&str>) -> Result<GhRelease> {
    let reply = github_get(url, token)?;
    if reply.status != 200 {
        return Err(github_failure(
            "检查官方版本",
            &reply,
            token.is_some(),
            now_unix(),
        ));
    }
    serde_json::from_slice(reply.body.trim_ascii())
        .map_err(|e| ImeeError::Other(format!("官方版本信息格式异常：{e}")))
}

#[derive(Deserialize)]
struct GhRateEnvelope {
    resources: GhRateResources,
}

#[derive(Deserialize)]
struct GhRateResources {
    core: GhRateInfo,
}

#[derive(Deserialize)]
struct GhRateInfo {
    limit: u64,
    remaining: u64,
    reset: u64,
}

fn parse_auth_status(reply: &ApiReply, now_unix: u64) -> Result<GithubAuthStatus> {
    if reply.status != 200 {
        return Err(github_failure("验证 GitHub 令牌", reply, true, now_unix));
    }
    let envelope: GhRateEnvelope = serde_json::from_slice(reply.body.trim_ascii())
        .map_err(|e| ImeeError::Other(format!("GitHub 配额信息格式异常：{e}")))?;
    let core = envelope.resources.core;
    if core.limit <= 60 {
        return Err(ImeeError::Other(format!(
            "验证 GitHub 令牌失败：GitHub 仍把请求计为匿名配额（{} 次/小时），说明认证头未被接受。请检查代理是否剥离 Authorization 头，并重新保存有效 PAT；Imee 不会把这种情况显示为已启用令牌鉴权。",
            core.limit
        )));
    }
    Ok(GithubAuthStatus {
        authenticated: true,
        limit: core.limit,
        remaining: core.remaining,
        reset_unix: core.reset,
        reset_after_seconds: core.reset.saturating_sub(now_unix),
    })
}

/// Validate a PAT against GitHub and report the authenticated core quota.
/// `GET /rate_limit` is documented by GitHub not to consume API quota.
pub fn inspect_github_token(token: &str) -> Result<GithubAuthStatus> {
    let token = normalize_pat(token)?;
    let reply = github_get(GITHUB_RATE_LIMIT_URL, Some(&token))?;
    parse_auth_status(&reply, now_unix())
}

fn normalize_digest(raw: &str) -> Option<String> {
    let value = raw.strip_prefix("sha256:")?.to_ascii_lowercase();
    (value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())).then_some(value)
}

fn remote_asset(asset: &GhAsset, prefix: &str, digest_required: bool) -> Result<RemoteAsset> {
    if !asset.browser_download_url.starts_with(prefix) {
        return Err(ImeeError::Other(format!(
            "拒绝非官方下载地址：{}",
            asset.browser_download_url
        )));
    }
    let digest = asset.digest.as_deref().and_then(normalize_digest);
    if digest_required && digest.is_none() {
        return Err(ImeeError::Other(format!(
            "官方资产 {} 缺少可校验的 SHA-256 摘要，已停止下载",
            asset.name
        )));
    }
    Ok(RemoteAsset {
        name: asset.name.clone(),
        size: asset.size,
        digest,
        url: asset.browser_download_url.clone(),
    })
}

/// Ask the official repositories for their latest stable Wanxiang release and
/// the mandatory LTS grammar model. No local files are changed.
pub fn check_upstream() -> Result<UpstreamRelease> {
    check_upstream_with_token(None)
}

/// Like [`check_upstream`], but attaches a GitHub PAT to the two official REST
/// API requests when supplied. Public release asset downloads stay on their
/// fixed github.com URLs and do not consume the REST API rate limit.
pub fn check_upstream_with_token(token: Option<&str>) -> Result<UpstreamRelease> {
    let release = api(
        &format!("{GITHUB_API_PREFIX}repos/{UPSTREAM_REPO}/releases/latest"),
        token,
    )?;
    if !release.tag_name.starts_with('v') {
        return Err(ImeeError::Other("官方最新发布没有有效版本标签".into()));
    }
    let mut assets = Vec::new();
    for info in EDITIONS {
        if let Some(a) = release.assets.iter().find(|a| a.name == info.asset) {
            assets.push(remote_asset(a, RELEASE_URL, true)?);
        }
    }
    if assets.is_empty() {
        return Err(ImeeError::Other(
            "官方最新发布中未找到预期的万象方案包".into(),
        ));
    }
    let gram_release = api(
        &format!("{GITHUB_API_PREFIX}repos/{GRAMMAR_REPO}/releases/tags/LTS"),
        token,
    )?;
    let ga = gram_release
        .assets
        .iter()
        .find(|a| a.name == "wanxiang-lts-zh-hans.gram")
        .ok_or_else(|| ImeeError::Other("官方 LTS 发布中未找到简体中文语法模型".into()))?;
    Ok(UpstreamRelease {
        repo: UPSTREAM_REPO.into(),
        tag: release.tag_name,
        published_at: release.published_at,
        page_url: release.html_url,
        assets,
        grammar_tag: gram_release.tag_name,
        grammar: remote_asset(ga, GRAMMAR_URLS[0], true)
            .or_else(|_| remote_asset(ga, GRAMMAR_URLS[1], true))?,
    })
}

pub fn load_managed(dir: &Path) -> Result<Option<ManagedInstall>> {
    let path = dir.join(MANIFEST_NAME);
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).at(&path)?;
    let manifest: ManagedInstall = serde_json::from_str(&text)
        .map_err(|e| ImeeError::Other(format!("{}: 托管清单损坏：{e}", path.display())))?;
    if manifest.version != 1 || manifest.repo != UPSTREAM_REPO {
        return Err(ImeeError::Other(format!(
            "{}: 不支持的托管清单版本",
            path.display()
        )));
    }
    Ok(Some(manifest))
}

pub fn update_status(dir: &Path, latest: &UpstreamRelease) -> Result<Option<UpdateStatus>> {
    let Some(installed) = load_managed(dir)? else {
        return Ok(None);
    };
    let mut reasons = Vec::new();
    if installed.release_tag != latest.tag {
        reasons.push(format!("方案包 {} → {}", installed.release_tag, latest.tag));
    }
    let expected_digest = latest
        .assets
        .iter()
        .find(|a| a.name == installed.asset_name)
        .and_then(|a| a.digest.clone());
    if expected_digest.is_some() && expected_digest != installed.asset_digest {
        reasons.push("官方方案包内容校验值变化".into());
    }
    if installed.grammar_digest != latest.grammar.digest {
        reasons.push("官方 LTS 语法模型更新".into());
    }
    Ok(Some(UpdateStatus {
        installed,
        latest: latest.clone(),
        update_available: !reasons.is_empty(),
        reasons,
    }))
}

struct Sha256 {
    state: [u32; 8],
    buffer: Vec<u8>,
    total: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: Vec::with_capacity(64),
            total: 0,
        }
    }
    fn update(&mut self, data: &[u8]) {
        self.total += data.len() as u64;
        self.buffer.extend_from_slice(data);
        let mut chunks = self.buffer.chunks_exact(64);
        for block in &mut chunks {
            let mut w = [0u32; 64];
            for (i, word) in block.chunks_exact(4).enumerate() {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let t1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(maj);
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(t1);
                d = c;
                c = b;
                b = a;
                a = t1.wrapping_add(t2);
            }
            for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                *s = s.wrapping_add(v);
            }
        }
        let rem = self.buffer.len() % 64;
        self.buffer.drain(..self.buffer.len() - rem);
    }
    fn finish(mut self) -> String {
        let bit_len = self.total * 8;
        self.buffer.push(0x80);
        while self.buffer.len() % 64 != 56 {
            self.buffer.push(0);
        }
        let mut tail: Vec<u8> = self.buffer.drain(..).collect();
        tail.extend_from_slice(&bit_len.to_be_bytes());
        // update() adds to total; feed final blocks directly through a detached
        // state so the encoded length remains the original message length.
        for block in tail.chunks_exact(64) {
            let mut w = [0u32; 64];
            for (i, word) in block.chunks_exact(4).enumerate() {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(w[i - 7])
                    .wrapping_add(s1);
            }
            let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let t1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(maj);
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(t1);
                d = c;
                c = b;
                b = a;
                a = t1.wrapping_add(t2);
            }
            for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                *s = s.wrapping_add(v);
            }
        }
        self.state.iter().map(|w| format!("{w:08x}")).collect()
    }
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub(crate) fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).at(path)?;
    let mut sha = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).at(path)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finish())
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn describe_download_failure(code: Option<i32>, stderr: &str, url: &str) -> String {
    let label = match code {
        Some(6) => "无法解析下载服务器域名（curl 6）",
        Some(7) => "无法连接到下载服务器（curl 7）",
        Some(18) => "传输中断，文件没有下载完整（curl 18）",
        Some(28) => "连接或传输超时（curl 28）",
        Some(35) => "HTTPS/TLS 握手或证书吊销检查失败（curl 35）",
        Some(47) => "重定向次数过多（curl 47）",
        Some(56) => "接收数据失败，连接被远端中断（curl 56）",
        Some(60) => "服务器 TLS 证书校验失败（curl 60）",
        Some(other) => {
            return format!(
                "下载中断或网络失败（curl {other}）：{url}。{}",
                stderr.trim()
            );
        }
        None => return format!("curl 下载进程被异常终止：{url}。{}", stderr.trim()),
    };
    let hint = match code {
        Some(35) => {
            "Imee 已启用 Windows 证书吊销“尽力检查”模式（联网可达时正常校验，仅吊销服务器离线时继续 TLS 握手）。若仍遇到 35，通常是公司 HTTPS 拦截/不受信任证书或 VPN 阻断，请检查代理、系统证书与网络。"
        }
        Some(60) => {
            "系统不信任下载服务器的 TLS 证书；请检查公司 HTTPS 拦截证书、系统时间或代理设置。"
        }
        Some(6 | 7 | 28 | 56) => {
            "请检查网络、VPN 或代理后重试；已下载的临时文件不会作为安装包使用。"
        }
        Some(18) => "网络连接中途断开；请保持网络稳定后重试；已下载的临时文件不会作为安装包使用。",
        Some(47) => "下载地址重定向异常，已停止；未修改本地词库。",
        _ => "请检查网络后重试；未修改本地词库。",
    };
    format!("下载中断或网络失败：{label}。地址：{url}。{hint}")
}

pub(crate) fn run_download(curl: &str, url: &str, dest: &Path, max_time: &str) -> Result<()> {
    let part = dest.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let output = Command::new(curl)
        .arg("-fL")
        .args(CURL_TLS_REVOCATION_ARGS)
        .args([
            "--silent",
            "--show-error",
            "--connect-timeout",
            "20",
            "--noproxy",
            "127.0.0.1,localhost,::1",
            "--retry",
            "2",
            "--retry-delay",
            "2",
            "--retry-connrefused",
            "--max-time",
            max_time,
            "--output",
        ])
        .arg(&part)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| ImeeError::Other(format!("无法启动 curl 下载：{e}")))?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&part);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ImeeError::Other(describe_download_failure(
            output.status.code(),
            &stderr,
            url,
        )));
    }
    std::fs::rename(&part, dest).at(dest)
}

fn verify_file(path: &Path, asset: &RemoteAsset) -> Result<String> {
    let len = std::fs::metadata(path).at(path)?.len();
    if len != asset.size {
        return Err(ImeeError::Other(format!(
            "{} 大小不符：期望 {} 字节，实际 {} 字节",
            asset.name, asset.size, len
        )));
    }
    let digest = sha256_file(path)?;
    if let Some(expected) = &asset.digest {
        if &digest != expected {
            return Err(ImeeError::Other(format!(
                "{} SHA-256 校验失败：期望 {expected}，实际 {digest}",
                asset.name
            )));
        }
    }
    Ok(digest)
}

fn find_package_root(dir: &Path, depth: usize) -> Option<PathBuf> {
    let has_schema = std::fs::read_dir(dir).ok()?.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        n.starts_with("wanxiang") && n.ends_with(".schema.yaml")
    });
    if has_schema && dir.join("default.yaml").is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            e.file_type().map(|t| t.is_dir()).unwrap_or(false)
                && !matches!(
                    e.file_name().to_string_lossy().as_ref(),
                    "__MACOSX" | ".git"
                )
        })
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for sub in dirs {
        if let Some(found) = find_package_root(&sub, depth - 1) {
            return Some(found);
        }
    }
    None
}

fn collect_files(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, PathBuf)>) -> Result<()> {
    let dir = root.join(rel);
    let mut entries: Vec<_> = std::fs::read_dir(&dir).at(&dir)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        if name == MANIFEST_NAME {
            continue;
        }
        let child = rel.join(&name);
        let ty = entry.file_type().at(entry.path())?;
        if ty.is_dir() {
            collect_files(root, &child, out)?;
        } else if ty.is_file() {
            out.push((child.clone(), root.join(&child)));
        }
    }
    Ok(())
}

fn rel_slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn validate_edition_and_scheme(edition_id: &str, scheme: &str) -> Result<()> {
    edition(edition_id)
        .ok_or_else(|| ImeeError::Other(format!("未知万象发行版本：{edition_id}")))?;
    if !INPUT_SCHEMES.contains(&scheme) {
        return Err(ImeeError::Other(format!(
            "未知万象输入方案：{scheme}。可选：{}",
            INPUT_SCHEMES.join("、")
        )));
    }
    Ok(())
}

/// Mirror upstream `replace_schema_content`: replace only values immediately
/// following `wanxiang_algebra:/<profile>/` that are known scheme names.
/// Auxiliary rules, fuzzy rules, comments and unrelated spectrum entries stay
/// byte-for-byte intact.
pub fn replace_scheme_tokens(content: &str, target_scheme: &str) -> (String, usize) {
    const PREFIX: &str = "wanxiang_algebra:/";
    let mut output = String::with_capacity(content.len());
    let mut rest = content;
    let mut replacements = 0usize;
    while let Some(pos) = rest.find(PREFIX) {
        output.push_str(&rest[..pos]);
        output.push_str(PREFIX);
        let after_prefix = &rest[pos + PREFIX.len()..];
        let Some(slash) = after_prefix.find('/') else {
            rest = after_prefix;
            continue;
        };
        let (profile_and_slash, after_profile) = after_prefix.split_at(slash + 1);
        output.push_str(profile_and_slash);
        let end = after_profile
            .find(|c: char| c.is_whitespace() || c == '#')
            .unwrap_or(after_profile.len());
        let (token, remainder) = after_profile.split_at(end);
        if INPUT_SCHEMES.contains(&token) {
            output.push_str(target_scheme);
            replacements += 1;
        } else {
            output.push_str(token);
        }
        rest = remainder;
    }
    output.push_str(rest);
    (output, replacements)
}

fn save_manifest(target: &Path, manifest: &ManagedInstall) -> Result<()> {
    let body =
        serde_json::to_string_pretty(manifest).map_err(|e| ImeeError::Other(e.to_string()))?;
    let mp = target.join(MANIFEST_NAME);
    let mtmp = target.join(format!("{MANIFEST_NAME}.tmp"));
    std::fs::write(&mtmp, format!("{body}\n")).at(&mtmp)?;
    let _ = std::fs::remove_file(&mp);
    std::fs::rename(&mtmp, &mp).at(&mp)?;
    Ok(())
}

/// Apply a base scheme to the five upstream `.custom.yaml` files without
/// downloading anything. Existing user-owned root files are edited only at
/// recognised scheme tokens; if absent they are generated from `custom/`.
pub fn apply_input_scheme(target: &Path, scheme: &str) -> Result<Vec<String>> {
    if !INPUT_SCHEMES.contains(&scheme) {
        return Err(ImeeError::Other(format!("未知万象输入方案：{scheme}")));
    }
    let mut manifest = load_managed(target)?.ok_or_else(|| {
        ImeeError::Other(format!(
            "{} 不是 Imee 托管目录，不会改写其中的个人配置",
            target.display()
        ))
    })?;
    let templates = target.join("custom");
    let main_files = [
        "wanxiang_pro.custom.yaml",
        "wanxiang.custom.yaml",
        "wanxiang_lite.custom.yaml",
        "wanxiang_pure.custom.yaml",
    ];
    let has_main = main_files
        .iter()
        .any(|n| target.join(n).is_file() || templates.join(n).is_file());
    if !has_main {
        return Err(ImeeError::Other(
            "此官方发行包未包含可切换输入方案的主 custom 模板".into(),
        ));
    }
    let candidates = [
        "wanxiang_pro.custom.yaml",
        "wanxiang.custom.yaml",
        "wanxiang_lite.custom.yaml",
        "wanxiang_pure.custom.yaml",
        "wanxiang_mixedcode.custom.yaml",
        "wanxiang_reverse.custom.yaml",
        "wanxiang_abbrev.custom.yaml",
        "wanxiang_phrase.custom.yaml",
        "wanxiang_english.custom.yaml",
    ];
    let mut log = Vec::new();
    for name in candidates {
        let dest = target.join(name);
        if dest.is_file() {
            let old = std::fs::read_to_string(&dest).at(&dest)?;
            let (new, hits) = replace_scheme_tokens(&old, scheme);
            if hits > 0 && new != old {
                let tmp = target.join(format!(".{name}.imee-scheme.tmp"));
                std::fs::write(&tmp, new).at(&tmp)?;
                let _ = std::fs::remove_file(&dest);
                std::fs::rename(&tmp, &dest).at(&dest)?;
                log.push(format!("updated:{name}"));
            } else if hits > 0 {
                log.push(format!("unchanged:{name}"));
            }
        } else {
            let source = templates.join(name);
            if !source.is_file() {
                continue;
            }
            let template = std::fs::read_to_string(&source).at(&source)?;
            let (new, _hits) = replace_scheme_tokens(&template, scheme);
            // Upstream's /flypy command generates all five root custom files,
            // including abbrev/phrase templates that contain only /26jian and
            // therefore have no scheme token to replace.
            std::fs::write(&dest, new).at(&dest)?;
            log.push(format!("created:{name}"));
        }
    }
    if !log.iter().any(|s| {
        s.ends_with("wanxiang_pro.custom.yaml")
            || s.ends_with("wanxiang.custom.yaml")
            || s.ends_with("wanxiang_lite.custom.yaml")
            || s.ends_with("wanxiang_pure.custom.yaml")
    }) {
        return Err(ImeeError::Other(format!(
            "未找到可切换到「{scheme}」的官方主方案配置；未修改托管清单"
        )));
    }
    manifest.scheme = Some(scheme.to_string());
    save_manifest(target, &manifest)?;
    Ok(log)
}

/// Download, verify, unpack and activate the selected official edition.
///
/// An existing unmanaged directory is never overwritten. Inside a directory
/// managed by Imee, upstream files that the user edited are preserved and
/// reported; all other files move to the verified new release.
pub fn install_or_update(target: &Path, edition_id: &str) -> Result<InstallReport> {
    install_or_update_with_scheme(target, edition_id, suggested_scheme(edition_id))
}

/// Download/update an official package and explicitly apply the chosen base
/// pinyin or double-pinyin mapping (independently of its auxiliary-code set).
pub fn install_or_update_with_scheme(
    target: &Path,
    edition_id: &str,
    scheme: &str,
) -> Result<InstallReport> {
    install_or_update_with_scheme_and_token(target, edition_id, scheme, None)
}

/// Download/update using a saved GitHub PAT for version discovery. Release
/// assets are public files fetched from fixed github.com URLs and are checked
/// by size and SHA-256 exactly as in the anonymous flow.
pub fn install_or_update_with_scheme_and_token(
    target: &Path,
    edition_id: &str,
    scheme: &str,
    token: Option<&str>,
) -> Result<InstallReport> {
    validate_edition_and_scheme(edition_id, scheme)?;
    let latest = check_upstream_with_token(token)?;
    install_from_release_with_scheme(target, edition_id, scheme, &latest)
}

pub fn install_from_release(
    target: &Path,
    edition_id: &str,
    latest: &UpstreamRelease,
) -> Result<InstallReport> {
    install_from_release_with_scheme(target, edition_id, suggested_scheme(edition_id), latest)
}

pub fn install_from_release_with_scheme(
    target: &Path,
    edition_id: &str,
    scheme: &str,
    latest: &UpstreamRelease,
) -> Result<InstallReport> {
    validate_edition_and_scheme(edition_id, scheme)?;
    let info = edition(edition_id)
        .ok_or_else(|| ImeeError::Other(format!("未知万象发行版本：{edition_id}")))?;
    let asset = latest
        .assets
        .iter()
        .find(|a| a.name == info.asset)
        .ok_or_else(|| {
            ImeeError::Other(format!("官方 {} 未提供此版本的 {}", latest.tag, info.asset))
        })?;
    if !asset.url.starts_with(RELEASE_URL)
        || !GRAMMAR_URLS
            .iter()
            .any(|p| latest.grammar.url.starts_with(p))
    {
        return Err(ImeeError::Other("下载地址不是官方仓库，已拒绝".into()));
    }
    let previous = load_managed(target)?;
    if target.exists() {
        if !target.is_dir() {
            return Err(ImeeError::Other("目标路径不是文件夹".into()));
        }
        let nonempty = std::fs::read_dir(target).at(target)?.next().is_some();
        if nonempty && previous.is_none() {
            return Err(ImeeError::Other(format!(
                "{} 已有文件但不是 Imee 托管目录；为保护你的配置不会覆盖。请选择新的空目录，或使用默认托管目录。已有词库仍可继续以只读方式使用。",
                target.display()
            )));
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp =
        TempDir(std::env::temp_dir().join(format!("imee-wanxiang-{}-{stamp}", std::process::id())));
    let extract = temp.0.join("extract");
    std::fs::create_dir_all(&extract).at(&extract)?;
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let archive = temp.0.join(&asset.name);
    run_download(curl, &asset.url, &archive, "900")?;
    let actual_digest = verify_file(&archive, asset)?;
    let tar = if cfg!(windows) { "tar.exe" } else { "tar" };
    let status = Command::new(tar)
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&extract)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| ImeeError::Other(format!("无法调用系统 tar 解包：{e}")))?;
    if !status.status.success() {
        return Err(ImeeError::Other(format!(
            "解包官方发布失败：{}",
            String::from_utf8_lossy(&status.stderr).trim()
        )));
    }
    let root = find_package_root(&extract, 2)
        .ok_or_else(|| ImeeError::Other("官方压缩包内没有找到万象方案根目录".into()))?;
    let source = inspect_source(&root)?;
    if !source.valid {
        return Err(ImeeError::Other(format!(
            "官方包结构未通过校验：{}",
            source.errors.join("；")
        )));
    }
    // Activate into target only after download, digest, extraction and schema
    // checks all succeeded. Stock grammar already checksum-matching can be kept.
    std::fs::create_dir_all(target).at(target)?;
    let grammar_target = target.join(&latest.grammar.name);
    let grammar_valid = grammar_target.is_file()
        && previous
            .as_ref()
            .map(|p| p.grammar_digest == latest.grammar.digest)
            .unwrap_or(false)
        && sha256_file(&grammar_target)
            .map(|d| Some(d) == latest.grammar.digest)
            .unwrap_or(false);
    let mut grammar_downloaded = false;
    if !grammar_valid {
        let staged = temp.0.join("grammar.download");
        run_download(curl, &latest.grammar.url, &staged, "1800")?;
        verify_file(&staged, &latest.grammar)?;
        let dest_part = target.join(format!("{}.imee-new", latest.grammar.name));
        std::fs::copy(&staged, &dest_part).at(&dest_part)?;
        if grammar_target.exists() {
            let _ = std::fs::remove_file(&grammar_target);
        }
        std::fs::rename(&dest_part, &grammar_target).at(&grammar_target)?;
        grammar_downloaded = true;
    }
    let mut files = Vec::new();
    collect_files(&root, Path::new(""), &mut files)?;
    let mut file_digests = BTreeMap::new();
    let mut files_installed = 0usize;
    let mut files_unchanged = 0usize;
    let mut preserved = Vec::new();
    for (rel, src) in files {
        let key = rel_slash(&rel);
        let dest = target.join(&rel);
        let new_digest = sha256_file(&src)?;
        if dest.is_file() {
            let current = sha256_file(&dest)?;
            let modified = previous
                .as_ref()
                .map(|p| {
                    p.file_digests
                        .get(&key)
                        .map(|old| old != &current)
                        .unwrap_or(true)
                })
                .unwrap_or(false);
            if modified || current == new_digest {
                if current == new_digest {
                    file_digests.insert(key, new_digest);
                    files_unchanged += 1;
                } else {
                    // Keep the user's version, but record which upstream file
                    // it replaces so subsequent updates keep protecting it.
                    file_digests.insert(key.clone(), new_digest);
                    preserved.push(key);
                }
                continue;
            }
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let stage = dest.with_file_name(format!(
            ".{}.imee-new-{}",
            dest.file_name().unwrap_or_default().to_string_lossy(),
            std::process::id()
        ));
        std::fs::copy(&src, &stage).at(&stage)?;
        if dest.exists() {
            let _ = std::fs::remove_file(&dest);
        }
        std::fs::rename(&stage, &dest).at(&dest)?;
        file_digests.insert(key, new_digest);
        files_installed += 1;
    }
    let manifest = ManagedInstall {
        version: 1,
        repo: UPSTREAM_REPO.into(),
        edition: edition_id.into(),
        release_tag: latest.tag.clone(),
        published_at: latest.published_at.clone(),
        asset_name: asset.name.clone(),
        asset_digest: Some(actual_digest),
        installed_at_unix: now_unix(),
        grammar_tag: latest.grammar_tag.clone(),
        grammar_name: latest.grammar.name.clone(),
        grammar_digest: latest.grammar.digest.clone(),
        grammar_size: latest.grammar.size,
        scheme: Some(scheme.to_string()),
        file_digests,
    };
    save_manifest(target, &manifest)?;
    // The official archives default to natural-code inside custom/ templates.
    // Initialize root custom files explicitly so Imee's first deploy already
    // uses the selected base scheme instead of requiring a manual /flypy entry.
    apply_input_scheme(target, scheme)?;
    Ok(InstallReport {
        target: target.to_path_buf(),
        release_tag: latest.tag.clone(),
        edition: edition_id.into(),
        scheme: scheme.to_string(),
        release_downloaded: true,
        grammar_downloaded,
        files_installed,
        files_unchanged,
        user_modified_preserved: preserved,
        grammar_path: grammar_target,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha256_matches_standard_vectors() {
        fn digest(data: &[u8]) -> String {
            let mut s = Sha256::new();
            s.update(data);
            s.finish()
        }
        assert_eq!(
            digest(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            digest(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }
    #[test]
    fn only_official_release_urls_and_digests_are_accepted() {
        let good = GhAsset {
            name: "a.zip".into(),
            size: 1,
            digest: Some(format!("sha256:{}", "a".repeat(64))),
            browser_download_url: format!("{RELEASE_URL}v1/a.zip"),
        };
        assert!(remote_asset(&good, RELEASE_URL, true).is_ok());
        let bad = GhAsset {
            browser_download_url: "https://evil.example/a.zip".into(),
            ..good
        };
        assert!(remote_asset(&bad, RELEASE_URL, true).is_err());
    }
    #[test]
    fn flypy_scheme_patch_changes_only_known_base_algebra_names() {
        let template = "patch:\n  speller/algebra:\n    __patch:\n      - wanxiang_algebra:/pro/自然码\n      # - wanxiang_algebra:/pro/小鹤双拼 可选\n      - wanxiang_algebra:/pro/直接辅助\n      - wanxiang_algebra:/模糊音_nl\n      - wanxiang_algebra:/pro/自然码提权\n";
        let (patched, hits) = replace_scheme_tokens(template, "小鹤双拼");
        assert_eq!(hits, 2);
        assert!(patched.contains("- wanxiang_algebra:/pro/小鹤双拼\n"));
        assert!(patched.contains("- wanxiang_algebra:/pro/直接辅助\n"));
        assert!(patched.contains("- wanxiang_algebra:/模糊音_nl\n"));
        assert!(patched.contains("/pro/自然码提权\n"));
        let (unchanged, hits) = replace_scheme_tokens(&patched, "小鹤双拼");
        assert_eq!(hits, 2);
        assert_eq!(unchanged, patched);
        assert!(
            replace_scheme_tokens(template, "小鹤双拼")
                .0
                .contains("小鹤双拼")
        );
    }
    #[test]
    fn suggested_flypy_base_is_xiaohe_and_legacy_manifest_defaults_to_none() {
        assert_eq!(suggested_scheme("flypy-fuzhu"), "小鹤双拼");
        assert_eq!(suggested_scheme("zrm-fuzhu"), "自然码");
        let manifest: ManagedInstall = serde_json::from_str(
            r#"{
          "version":1,"repo":"amzxyz/rime-wanxiang","edition":"flypy-fuzhu",
          "release_tag":"v18.4.1","published_at":"x","asset_name":"a",
          "asset_digest":null,"installed_at_unix":1,"grammar_tag":"LTS",
          "grammar_name":"g","grammar_digest":null,"grammar_size":1,"file_digests":{}
        }"#,
        )
        .unwrap();
        assert_eq!(manifest.scheme, None);
    }

    fn fake_classic_pat() -> String {
        format!("ghp_{}", "A".repeat(36))
    }

    fn sample_reply(status: u16, headers: &[(&str, &str)], body: &str) -> ApiReply {
        ApiReply {
            status,
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), (*v).to_string()))
                .collect(),
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn curl_reply_parser_keeps_final_headers_and_json_body() {
        let raw = b"HTTP/1.1 200 Connection established\r\n\r\nHTTP/2 403\r\nX-RateLimit-Limit: 5000\r\nX-RateLimit-Remaining: 0\r\nX-RateLimit-Reset: 1800001800\r\nContent-Type: application/json\r\n\r\n{\"message\":\"rate limited\"}\n__IMEE_CURL_STATUS__:403";
        let reply = parse_api_reply(raw).unwrap();
        assert_eq!(reply.status, 403);
        assert_eq!(reply.header_u64("x-ratelimit-limit"), Some(5000));
        assert_eq!(reply.header_u64("x-ratelimit-remaining"), Some(0));
        assert_eq!(reply.header_u64("x-ratelimit-reset"), Some(1_800_001_800));
        assert_eq!(reply.header("content-type"), Some("application/json"));
        assert_eq!(reply.github_message().as_deref(), Some("rate limited"));
        assert!(reply.body.starts_with(b"{"));
        assert!(parse_api_reply(b"HTTP/2 200\r\n\r\n{}").is_err());
    }

    #[test]
    fn bearer_config_is_pinned_and_never_accepts_injected_text() {
        let token = fake_classic_pat();
        let config = String::from_utf8(curl_auth_config(&token).unwrap()).unwrap();
        assert_eq!(
            config,
            format!("header = \"Authorization: Bearer {token}\"\n")
        );
        let injected = format!("{token}\nheader = \"X-Leak: yes\"");
        let err = curl_auth_config(&injected).unwrap_err().to_string();
        assert!(!err.contains(&token));
        assert!(!err.contains("X-Leak"));
        let err = github_get("https://evil.example/rate_limit", Some(&token))
            .unwrap_err()
            .to_string();
        assert!(err.contains("api.github.com"));
        assert!(!err.contains(&token));

        // GitHub canonicalizes renamed repositories to an API path; that and
        // same-origin absolute URLs are allowed, every other redirect target is
        // rejected before curl can receive the bearer header.
        assert_eq!(
            next_github_url("/repositories/880034560/releases/tags/LTS").unwrap(),
            "https://api.github.com/repositories/880034560/releases/tags/LTS"
        );
        assert_eq!(
            next_github_url("https://api.github.com/repositories/42/releases/latest").unwrap(),
            "https://api.github.com/repositories/42/releases/latest"
        );
        for target in [
            "https://evil.example/releases",
            "//evil.example/releases",
            "http://api.github.com/repositories/42/releases",
            "https://api.github.com.evil.example/repositories/42/releases",
            "repositories/42/releases",
        ] {
            let err = next_github_url(target).unwrap_err().to_string();
            assert!(err.contains("非 https://api.github.com"), "{target}: {err}");
            assert!(!err.contains(&token));
        }
    }

    #[test]
    fn rate_limit_and_auth_failures_are_actionable_without_credentials() {
        let now = 1_800_000_000u64;
        let reset = (now + 1830).to_string();
        let anon = sample_reply(
            403,
            &[
                ("x-ratelimit-limit", "60"),
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", &reset),
            ],
            r#"{"message":"API rate limit exceeded for 203.0.113.10."}"#,
        );
        let anonymous = github_failure("检查官方版本", &anon, false, now).to_string();
        assert!(anonymous.contains("匿名配额已受限"), "{anonymous}");
        assert!(
            anonymous.contains("保存 Personal Access Token"),
            "{anonymous}"
        );
        assert!(anonymous.contains("60 次/小时") && anonymous.contains("5000 次/小时"));
        assert!(anonymous.contains("约 31 分钟后重置"), "{anonymous}");
        assert!(anonymous.contains("HTTP 403"), "{anonymous}");

        let token = fake_classic_pat();
        let reset_token = (now + 7200).to_string();
        let exhausted = sample_reply(
            403,
            &[
                ("x-ratelimit-limit", "5000"),
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", &reset_token),
            ],
            r#"{"message":"API rate limit exceeded"}"#,
        );
        let authenticated = github_failure("检查官方版本", &exhausted, true, now).to_string();
        assert!(authenticated.contains("已确认 PAT 身份"), "{authenticated}");
        assert!(authenticated.contains("剩余 0/5000"), "{authenticated}");
        assert!(authenticated.contains("约 2 小时后重置"), "{authenticated}");
        assert!(authenticated.contains("不会自动降级为匿名请求"));
        assert!(!authenticated.contains("匿名配额已受限"));
        assert!(!authenticated.contains(&token));

        let secondary = sample_reply(
            429,
            &[
                ("retry-after", "45"),
                ("x-ratelimit-limit", "5000"),
                ("x-ratelimit-remaining", "4999"),
            ],
            r#"{"message":"You have exceeded a secondary rate limit"}"#,
        );
        let secondary = github_failure("检查官方版本", &secondary, true, now).to_string();
        assert!(secondary.contains("次级限流或滥用防护"));
        assert!(secondary.contains("约 45 秒后可重试"));

        let unauthorized = sample_reply(401, &[], r#"{"message":"Bad credentials"}"#);
        let invalid = github_failure("验证 GitHub 令牌", &unauthorized, true, now).to_string();
        assert!(invalid.contains("HTTP 401") && invalid.contains("无效、已过期或已撤销"));
        assert!(invalid.contains("不会在令牌失败时自动降级为匿名请求"));
        assert!(!invalid.contains(&token));
    }

    #[test]
    fn authenticated_quota_must_exceed_anonymous_limit() {
        let now = 1_800_000_000u64;
        let body = format!(
            r#"{{"resources":{{"core":{{"limit":5000,"used":2,"remaining":4998,"reset":{}}}}},"rate":{{"limit":5000}}}}"#,
            now + 1200
        );
        let status = parse_auth_status(&sample_reply(200, &[], &body), now).unwrap();
        assert!(status.authenticated);
        assert_eq!(status.limit, 5000);
        assert_eq!(status.remaining, 4998);
        assert_eq!(status.reset_unix, now + 1200);
        assert_eq!(status.reset_after_seconds, 1200);

        let anonymous_quota =
            r#"{"resources":{"core":{"limit":60,"remaining":59,"reset":1800003600}}}"#;
        let err = parse_auth_status(&sample_reply(200, &[], anonymous_quota), now)
            .unwrap_err()
            .to_string();
        assert!(err.contains("仍把请求计为匿名配额"), "{err}");
        assert!(err.contains("Authorization"));

        let unauthorized = parse_auth_status(&sample_reply(401, &[], "{}"), now)
            .unwrap_err()
            .to_string();
        assert!(unauthorized.contains("令牌鉴权失败"), "{unauthorized}");
    }

    #[test]
    fn windows_tls_revocation_compat_and_download_failures_are_explicit() {
        #[cfg(windows)]
        assert_eq!(CURL_TLS_REVOCATION_ARGS, &["--ssl-revoke-best-effort"]);
        let url = "https://github.com/amzxyz/rime-wanxiang/releases/download/v18.4.1/rime-wanxiang-flypy-fuzhu.zip";
        let tls = describe_download_failure(Some(35), "schannel: CRYPT_E_REVOCATION_OFFLINE", url);
        assert!(tls.contains("证书吊销检查失败（curl 35）"), "{tls}");
        assert!(tls.contains("尽力检查"), "{tls}");
        assert!(tls.contains("公司 HTTPS 拦截"), "{tls}");
        assert!(tls.contains(url));
        assert!(!tls.contains("CRYPT_E_REVOCATION_OFFLINE"));

        let timeout = describe_download_failure(Some(28), "operation timed out", url);
        assert!(timeout.contains("连接或传输超时（curl 28）"), "{timeout}");
        assert!(timeout.contains("不会作为安装包使用"), "{timeout}");
        let unknown = describe_download_failure(Some(99), "some curl detail", url);
        assert!(unknown.contains("curl 99") && unknown.contains("some curl detail"));
        let killed = describe_download_failure(None, "terminated", url);
        assert!(killed.contains("异常终止"));
    }

    #[test]
    fn run_download_handles_a_local_http_response_and_leaves_no_part_file() {
        use std::net::TcpListener;
        use std::thread;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let payload = b"imee-download-smoke-payload";
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request).unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            stream.write_all(payload).unwrap();
            stream.flush().unwrap();
        });
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("asset.bin");
        let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
        run_download(curl, &format!("http://{address}/asset.bin"), &dest, "20").unwrap();
        server.join().unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), payload);
        assert!(!dest.with_extension("part").exists());
    }

    #[test]
    fn curl_transport_adds_bearer_via_stdin_only_when_a_token_is_supplied() {
        use std::net::{TcpListener, TcpStream};
        use std::sync::mpsc;
        use std::thread;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let reset = 4_000_000_000u64;
        let token = fake_classic_pat();
        let (seen_tx, seen_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            for index in 0..2 {
                let (mut stream, _): (TcpStream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    let n = stream.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                seen_tx
                    .send(String::from_utf8_lossy(&request).into_owned())
                    .unwrap();
                let (limit, remaining) = if index == 0 { (60, 59) } else { (5000, 4998) };
                let body = format!(
                    r#"{{"resources":{{"core":{{"limit":{limit},"remaining":{remaining},"reset":{reset}}}}}}}"#
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nX-RateLimit-Limit: {limit}\r\nX-RateLimit-Remaining: {remaining}\r\nX-RateLimit-Reset: {reset}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                stream.write_all(response.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        });
        let url = format!("http://{address}/rate_limit");
        let anonymous_reply = curl_get(&url, None).unwrap();
        assert_eq!(anonymous_reply.status, 200);
        assert_eq!(
            parse_auth_status(&anonymous_reply, 3_999_999_000)
                .unwrap_err()
                .to_string(),
            "验证 GitHub 令牌失败：GitHub 仍把请求计为匿名配额（60 次/小时），说明认证头未被接受。请检查代理是否剥离 Authorization 头，并重新保存有效 PAT；Imee 不会把这种情况显示为已启用令牌鉴权。"
        );

        let authenticated_reply = curl_get(&url, Some(&token)).unwrap();
        let status = parse_auth_status(&authenticated_reply, 3_999_999_000).unwrap();
        assert!(status.authenticated);
        assert_eq!(status.limit, 5000);
        assert_eq!(status.remaining, 4998);
        assert_eq!(status.reset_after_seconds, 1000);
        let first = seen_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = seen_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        server.join().unwrap();

        assert!(first.starts_with("GET /rate_limit HTTP/"), "{first}");
        let lower_first = first.to_ascii_lowercase();
        assert!(
            !lower_first.contains("\r\nauthorization:"),
            "anonymous request had auth"
        );
        assert!(lower_first.contains("\r\naccept: application/vnd.github+json"));
        assert!(lower_first.contains("\r\nx-github-api-version: 2022-11-28"));
        assert!(second.starts_with("GET /rate_limit HTTP/"), "{second}");
        let lower_second = second.to_ascii_lowercase();
        assert!(
            lower_second.contains(&format!(
                "\r\nauthorization: bearer {}",
                token.to_ascii_lowercase()
            )),
            "authenticated request did not carry the bearer token: {second}"
        );
    }
}
