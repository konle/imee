//! Source inspection and a non-destructive working mirror of a Wanxiang directory.

use crate::catalog::{Catalog, build_catalog};
use crate::error::{ImeeError, IoContext, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SourceInspection {
    pub path: PathBuf,
    pub valid: bool,
    pub ready: bool,
    pub kind: String,
    pub edition: String,
    pub is_wanxiang: bool,
    pub schemas: Vec<SchemaBrief>,
    pub default_enabled: Vec<String>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub counts: SourceCounts,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct SourceCounts {
    pub schema_files: usize,
    pub dict_files: usize,
    pub dict_bytes: u64,
    pub lua_files: usize,
    pub grammar_files: usize,
    pub grammar_bytes: u64,
    pub grammar_names: Vec<String>,
    pub has_opencc: bool,
    pub has_lua_dir: bool,
    pub total_source_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SchemaBrief {
    pub id: String,
    pub name: String,
    pub switches: usize,
    pub role: String,
}

const GENERATED_DIR_NAMES: &[&str] = &[
    "build",
    "updatecache",
    "sync",
    "logs",
    "log",
    ".git",
    "target",
    "__pycache__",
    ".idea",
    ".vscode",
];

fn is_generated_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    GENERATED_DIR_NAMES.contains(&lower.as_str())
        || lower.ends_with(".userdb")
        || lower.contains(".userdb.")
        || lower.starts_with("rime.imee")
        || lower == "node_modules"
}

fn is_ignored_root_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with(".imee-")
        || matches!(
            lower.as_str(),
            "installation.yaml"
                | "user.yaml"
                | "version.txt"
                | "weasel.yaml"
                | "weasel.custom.yaml"
        )
        || lower.ends_with(".md")
        || lower.ends_with(".jpg")
        || lower.ends_with(".png")
}

fn generated_skip_reason(rel: &str) -> bool {
    rel.split('/').any(|part| is_generated_dir(part))
}

fn classify_edition(schema_ids: &[String]) -> (String, String) {
    let lower: Vec<String> = schema_ids.iter().map(|s| s.to_ascii_lowercase()).collect();
    let has = |needle: &str| lower.iter().any(|s| s == needle);
    let wanxiang = lower.iter().any(|s| s.starts_with("wanxiang"));
    if has("wanxiang_pro") {
        ("万象词库".into(), "万象 Pro".into())
    } else if has("wanxiang_lite") {
        ("万象词库".into(), "万象 Lite".into())
    } else if has("wanxiang_pure") {
        ("万象词库".into(), "万象 Pure".into())
    } else if wanxiang {
        ("万象词库".into(), "万象 Base".into())
    } else {
        ("Rime 方案".into(), "通用 Rime".into())
    }
}

/// Inspect a user-supplied directory without writing anything to it.
pub fn inspect_source(path: &Path) -> Result<SourceInspection> {
    if !path.exists() {
        return Err(ImeeError::WanxiangMissing(path.to_path_buf()));
    }
    if !path.is_dir() {
        return Err(ImeeError::WanxiangInvalid {
            path: path.to_path_buf(),
            reason: "所选路径不是文件夹。请选择解压后的万象词库根目录（其中直接包含 wanxiang_pro.schema.yaml）。".into(),
        });
    }
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let catalog: Catalog = match build_catalog(path) {
        Ok(c) => c,
        Err(e) => {
            return Ok(SourceInspection {
                path: path.to_path_buf(),
                valid: false,
                ready: false,
                kind: "未知".into(),
                edition: "未知".into(),
                is_wanxiang: false,
                schemas: Vec::new(),
                default_enabled: Vec::new(),
                warnings,
                errors: vec![format!("读取方案目录失败：{e}")],
                counts: SourceCounts::default(),
            });
        }
    };
    if catalog.schemas.is_empty() {
        errors.push("目录根层没有可解析的 *.schema.yaml。常见原因：解压后多套了一层文件夹，或只选择了 custom 子目录。# 请选择直接包含 wanxiang_pro.schema.yaml、default.yaml、dicts/、lua/ 的那一层。".into());
    }
    let mut counts = SourceCounts {
        schema_files: catalog.schemas.len(),
        ..Default::default()
    };
    counts.has_lua_dir = path.join("lua").is_dir();
    counts.has_opencc = path.join("opencc").is_dir();
    fn walk(root: &Path, dir: &Path, counts: &mut SourceCounts, depth: usize) {
        if depth > 8 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if is_generated_dir(&name) {
                    continue;
                }
                walk(root, &p, counts, depth + 1);
            } else if meta.is_file() {
                let rel = p
                    .strip_prefix(root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                if generated_skip_reason(&rel) {
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                counts.total_source_bytes += meta.len();
                if lower.ends_with(".dict.yaml") {
                    counts.dict_files += 1;
                    counts.dict_bytes += meta.len();
                } else if lower.ends_with(".lua") && rel.starts_with("lua/") {
                    counts.lua_files += 1;
                } else if lower.ends_with(".gram") {
                    counts.grammar_files += 1;
                    counts.grammar_bytes += meta.len();
                    counts.grammar_names.push(name);
                }
            }
        }
    }
    walk(path, path, &mut counts, 0);
    let schema_ids: Vec<String> = catalog.schemas.iter().map(|s| s.id.clone()).collect();
    let (kind, edition) = classify_edition(&schema_ids);
    let is_wanxiang = kind == "万象词库";
    if is_wanxiang {
        if counts.dict_files == 0 {
            errors.push(
                "未找到任何 .dict.yaml 词库文件。万象词库需要同时包含方案和词典，请重新完整解压。"
                    .into(),
            );
        }
        if !counts.has_lua_dir || counts.lua_files == 0 {
            warnings.push("未检测到 lua/ 目录或 Lua 脚本：原生 Rime 候选仍可使用，但万象的辅助码提示、拆字、计算器等 Lua 能力将不可用。".into());
        }
        if counts.grammar_files == 0 {
            warnings.push("未检测到语法模型 *.gram：基本输入不受影响；整句预测和上下文排序质量会下降。Pro / Base 请同时放入 wanxiang-lts-zh-hans.gram。".into());
        }
        if !counts.has_opencc {
            warnings.push("未检测到 opencc/ 目录：若方案开启简繁转换可能缺少映射文件。".into());
        }
        if !catalog.schemas.iter().any(|s| s.id == "wanxiang_pro") && counts.lua_files > 0 {
            let pro_schema = catalog
                .schemas
                .iter()
                .any(|s| s.id.starts_with("wanxiang_") && s.switches.len() > 4);
            if !pro_schema {
                warnings.push("未发现万象主方案（wanxiang_pro / wanxiang / wanxiang_lite / wanxiang_pure）；当前仅检测到组件方案，请确认选择的是完整的词库目录。".into());
            }
        }
    }
    for w in &catalog.warnings {
        warnings.push(w.clone());
    }
    let schemas = catalog
        .schemas
        .iter()
        .map(|s| SchemaBrief {
            id: s.id.clone(),
            name: s.name.clone(),
            switches: s.switches.len(),
            role: s.role.clone(),
        })
        .collect();
    let valid = errors.is_empty() && !catalog.schemas.is_empty();
    Ok(SourceInspection {
        path: path.to_path_buf(),
        valid,
        ready: valid,
        kind,
        edition,
        is_wanxiang,
        schemas,
        default_enabled: catalog.default_enabled,
        warnings,
        errors,
        counts,
    })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MirrorEntry {
    len: u64,
    mtime_ns: u128,
    linked: bool,
    /// Whether the mirror owns this file (all synced files do). Generated user data is never tracked.
    source_mtime_ns: u128,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct MirrorManifest {
    entries: BTreeMap<String, MirrorEntry>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MirrorReport {
    pub source: PathBuf,
    pub target: PathBuf,
    pub total_files: usize,
    pub copied_files: usize,
    pub linked_files: usize,
    pub reused_files: usize,
    pub removed_files: usize,
    pub copied_bytes: u64,
    pub linked_bytes: u64,
    pub warnings: Vec<String>,
}

fn mtime_ns(meta: &std::fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn wants_hardlink(rel: &str, len: u64) -> bool {
    rel.ends_with(".gram")
        || rel.ends_with(".dict.yaml")
        || rel.ends_with(".bin")
        || rel.starts_with("dicts/")
        || rel.starts_with("opencc/")
        || rel.starts_with("lua/data/")
        || len >= 4 * 1024 * 1024
}

fn collect_source_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>, relative: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let rel = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            if is_generated_dir(&name) {
                continue;
            }
            collect_source_files(root, &path, out, &rel);
        } else if meta.is_file() {
            if relative.is_empty() && is_ignored_root_file(&name) {
                continue;
            }
            if generated_skip_reason(&rel) {
                continue;
            }
            out.push((rel, path));
        }
    }
}

/// Mirror only source configuration/assets into Imee's own working directory.
///  - Wanxiang source files are never written, renamed, or deleted.
///  - Large read-only assets (dictionary sources, grammar model, Lua data, OpenCC)
///    are hard-linked when on the same volume, avoiding hundreds of MB of copies.
///  - All generated state (build/, *.userdb, logs) stays inside Imee's workspace.
pub fn mirror_source(source: &Path, target: &Path, manifest_path: &Path) -> Result<MirrorReport> {
    let inspection = inspect_source(source)?;
    if !inspection.valid {
        return Err(ImeeError::WanxiangInvalid {
            path: source.to_path_buf(),
            reason: inspection.errors.join("\n"),
        });
    }
    let canonical_source = std::fs::canonicalize(source).at(source)?;
    std::fs::create_dir_all(target).at(target)?;
    let canonical_target = std::fs::canonicalize(target).at(target)?;
    if canonical_target == canonical_source || canonical_target.starts_with(&canonical_source) {
        return Err(ImeeError::Config(format!(
            "Imee 工作区 {} 不能位于万象源目录 {} 内。请把 IMEE_HOME 指向其它目录。",
            target.display(),
            source.display()
        )));
    }
    let old: MirrorManifest = std::fs::read_to_string(manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut files = Vec::new();
    collect_source_files(&canonical_source, &canonical_source, &mut files, "");
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut report = MirrorReport {
        source: canonical_source.clone(),
        target: canonical_target.clone(),
        ..Default::default()
    };
    let mut entries = BTreeMap::new();
    let mut current = BTreeSet::new();
    for (rel, src) in &files {
        let meta = std::fs::metadata(src).at(src)?;
        let len = meta.len();
        let mtime = mtime_ns(&meta);
        let dest = canonical_target.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let mut reused = false;
        if let Ok(dest_meta) = std::fs::metadata(&dest) {
            if dest_meta.is_file() && dest_meta.len() == len && mtime_ns(&dest_meta) == mtime {
                if let Some(prev) = old.entries.get(rel) {
                    if prev.len == len
                        && prev.source_mtime_ns == mtime
                        && prev.linked == prev.linked
                    {
                        reused = true;
                    }
                }
            }
        }
        let mut linked = old.entries.get(rel).map(|e| e.linked).unwrap_or(false);
        if !reused {
            if dest.exists() {
                // Remove only the mirror file itself, never directories or untracked generated data.
                if old.entries.contains_key(rel) || dest.is_file() {
                    std::fs::remove_file(&dest).at(&dest)?;
                }
            }
            let can_link = wants_hardlink(rel, len);
            if can_link {
                match std::fs::hard_link(src, &dest) {
                    Ok(()) => {
                        linked = true;
                        report.linked_files += 1;
                        report.linked_bytes += len;
                    }
                    Err(_) => {
                        linked = false;
                        std::fs::copy(src, &dest).at(&dest)?;
                        report.copied_files += 1;
                        report.copied_bytes += len;
                    }
                }
            } else {
                linked = false;
                std::fs::copy(src, &dest).at(&dest)?;
                report.copied_files += 1;
                report.copied_bytes += len;
            }
        } else {
            report.reused_files += 1;
        }
        let actual_mtime = std::fs::metadata(&dest).map(|m| mtime_ns(&m)).unwrap_or(0);
        entries.insert(
            rel.clone(),
            MirrorEntry {
                len,
                mtime_ns: actual_mtime,
                linked,
                source_mtime_ns: mtime,
            },
        );
        current.insert(rel.clone());
        report.total_files += 1;
    }
    // Remove files that used to be mirrored but disappeared from the source. Only
    // paths recorded in our manifest are candidates, so user dictionaries are safe.
    for rel in old.entries.keys() {
        if !current.contains(rel) {
            let dest = canonical_target.join(rel);
            if dest.is_file() {
                std::fs::remove_file(&dest).at(&dest)?;
                report.removed_files += 1;
                let mut parent = dest.parent();
                while let Some(dir) = parent {
                    if dir == canonical_target {
                        break;
                    }
                    if std::fs::remove_dir(dir).is_err() {
                        break;
                    }
                    parent = dir.parent();
                }
            }
        }
    }
    let manifest = MirrorManifest { entries };
    if let Some(parent) = manifest_path.parent() {
        std::fs::create_dir_all(parent).at(parent)?;
    }
    let body =
        serde_json::to_string_pretty(&manifest).map_err(|e| ImeeError::Other(e.to_string()))?;
    std::fs::write(manifest_path, body).at(manifest_path)?;
    Ok(report)
}
