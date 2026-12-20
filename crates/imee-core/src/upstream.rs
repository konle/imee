//! Official Wanxiang release discovery and managed, checksum-verified installs.
//!
//! This module never downloads from an arbitrary URL supplied by a user. Only
//! GitHub release assets in the official `amzxyz/rime-wanxiang` and
//! `amzxyz/RIME-LMDG` repositories are accepted.

use crate::error::{ImeeError, IoContext, Result};
use crate::workspace::inspect_source;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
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
        label: "万象 Pro · 自然码辅助",
        detail: "双拼 + 自然码辅助码（Pro 常用选择）",
    },
    EditionInfo {
        id: "flypy-fuzhu",
        asset: "rime-wanxiang-flypy-fuzhu.zip",
        label: "万象 Pro · 小鹤辅助",
        detail: "小鹤双拼 + 小鹤辅助码",
    },
    EditionInfo {
        id: "wx-fuzhu",
        asset: "rime-wanxiang-wx-fuzhu.zip",
        label: "万象 Pro · 万象辅助",
        detail: "双拼 + 万象辅助码",
    },
    EditionInfo {
        id: "shouyou-fuzhu",
        asset: "rime-wanxiang-shouyou-fuzhu.zip",
        label: "万象 Pro · 首右辅助",
        detail: "双拼 + 首右辅助码",
    },
    EditionInfo {
        id: "shyplus-fuzhu",
        asset: "rime-wanxiang-shyplus-fuzhu.zip",
        label: "万象 Pro · 首右+辅助",
        detail: "首右增强辅助方案",
    },
    EditionInfo {
        id: "tiger-fuzhu",
        asset: "rime-wanxiang-tiger-fuzhu.zip",
        label: "万象 Pro · 虎码首末辅助",
        detail: "双拼 + 虎码首末辅助码",
    },
    EditionInfo {
        id: "moqi-fuzhu",
        asset: "rime-wanxiang-moqi-fuzhu.zip",
        label: "万象 Pro · 墨奇辅助",
        detail: "双拼 + 墨奇辅助码",
    },
    EditionInfo {
        id: "wubi-fuzhu",
        asset: "rime-wanxiang-wubi-fuzhu.zip",
        label: "万象 Pro · 五笔前2辅助",
        detail: "双拼 + 五笔前二字辅助",
    },
    EditionInfo {
        id: "hanxin-fuzhu",
        asset: "rime-wanxiang-hanxin-fuzhu.zip",
        label: "万象 Pro · 汉心辅助",
        detail: "双拼 + 汉心辅助码",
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

fn api(url: &str) -> Result<GhRelease> {
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let out = Command::new(curl)
        .args([
            "-fsSL",
            "--connect-timeout",
            "15",
            "--max-time",
            "40",
            "-A",
            concat!("Imee-IME/", env!("CARGO_PKG_VERSION")),
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "X-GitHub-Api-Version: 2022-11-28",
            url,
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| ImeeError::Other(format!("无法启动 curl 检查官方版本：{e}")))?;
    if !out.status.success() {
        let reason = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(ImeeError::Other(format!(
            "检查官方版本失败（可能是网络不可达或 GitHub API 暂时限流）：{reason}"
        )));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| ImeeError::Other(format!("官方版本信息格式异常：{e}")))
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
    let release = api(&format!(
        "https://api.github.com/repos/{UPSTREAM_REPO}/releases/latest"
    ))?;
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
    let gram_release = api(&format!(
        "https://api.github.com/repos/{GRAMMAR_REPO}/releases/tags/LTS"
    ))?;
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

fn sha256_file(path: &Path) -> Result<String> {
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

fn run_download(curl: &str, url: &str, dest: &Path, max_time: &str) -> Result<()> {
    let part = dest.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let status = Command::new(curl)
        .args([
            "-fL",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "20",
            "--retry",
            "2",
            "--retry-delay",
            "2",
            "--max-time",
            max_time,
            "--output",
        ])
        .arg(&part)
        .arg(url)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| ImeeError::Other(format!("无法启动 curl 下载：{e}")))?;
    if !status.success() {
        let _ = std::fs::remove_file(&part);
        return Err(ImeeError::Other(format!(
            "下载中断或网络失败（curl {status}）：{url}"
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

/// Download, verify, unpack and activate the selected official edition.
///
/// An existing unmanaged directory is never overwritten. Inside a directory
/// managed by Imee, upstream files that the user edited are preserved and
/// reported; all other files move to the verified new release.
pub fn install_or_update(target: &Path, edition_id: &str) -> Result<InstallReport> {
    edition(edition_id)
        .ok_or_else(|| ImeeError::Other(format!("未知万象发行版本：{edition_id}")))?;
    let latest = check_upstream()?;
    install_from_release(target, edition_id, &latest)
}

pub fn install_from_release(
    target: &Path,
    edition_id: &str,
    latest: &UpstreamRelease,
) -> Result<InstallReport> {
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
        file_digests,
    };
    let body =
        serde_json::to_string_pretty(&manifest).map_err(|e| ImeeError::Other(e.to_string()))?;
    let mp = target.join(MANIFEST_NAME);
    let mtmp = target.join(format!("{MANIFEST_NAME}.tmp"));
    std::fs::write(&mtmp, format!("{body}\n")).at(&mtmp)?;
    let _ = std::fs::remove_file(&mp);
    std::fs::rename(&mtmp, &mp).at(&mp)?;
    Ok(InstallReport {
        target: target.to_path_buf(),
        release_tag: latest.tag.clone(),
        edition: edition_id.into(),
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
}
