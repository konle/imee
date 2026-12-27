//! Wanxiang optional dictionary discovery, conversion and workspace overlays.
//!
//! The Wanxiang source directory is always treated as read-only. Optional
//! dictionary files are cached under Imee's own state directory, converted for
//! the active schema variant (Pro/Lite/Base), and linked into the workspace
//! dictionary YAML at deploy time. User selections live in `settings.json`, so
//! updating the Wanxiang source package cannot erase them.

use crate::config::{AppPaths, Settings};
use crate::error::{ImeeError, IoContext, Result};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const EXTRA_DICT_BASE_URL: &str =
    "https://raw.githubusercontent.com/amzxyz/rime-wanxiang-data/wanxiang/dicts/";

#[derive(Clone, Copy, Debug)]
pub struct ExtraDictSpec {
    pub id: &'static str,
    pub label: &'static str,
}

/// Keep this in sync with the official `extra-dicts.json` catalog, with a
/// built-in fallback so the control panel works offline once files are cached.
pub const EXTRA_DICTS: &[ExtraDictSpec] = &[
    ExtraDictSpec {
        id: "shici",
        label: "诗词大全",
    },
    ExtraDictSpec {
        id: "wuzhong",
        label: "物种多样性 / 动植物名称",
    },
    ExtraDictSpec {
        id: "huaxue",
        label: "化学词库",
    },
    ExtraDictSpec {
        id: "yaopin",
        label: "药品词库",
    },
    ExtraDictSpec {
        id: "yixue",
        label: "医学词库",
    },
    ExtraDictSpec {
        id: "fangyan",
        label: "国内方言词库",
    },
    ExtraDictSpec {
        id: "taifeng",
        label: "台风词库",
    },
];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DictionaryItem {
    pub id: String,
    pub label: String,
    pub table: String,
    pub file_name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OptionalDictionary {
    pub id: String,
    pub label: String,
    /// Rime `import_tables` entry, for example `dicts/wuzhong.pro`.
    pub table: String,
    /// File name under `dicts/`, for example `wuzhong.pro.dict.yaml`.
    pub file_name: String,
    /// Enabled by the source dictionary's uncommented `import_tables`.
    #[serde(default)]
    pub source_active: bool,
    /// File is already present in the source tree or Imee's local cache.
    #[serde(default)]
    pub available: bool,
    /// Can be fetched from the official extra-dictionary data source.
    #[serde(default)]
    pub downloadable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SchemaDictionaries {
    pub schema_id: String,
    pub dictionary: String,
    pub core: Vec<DictionaryItem>,
    pub optional: Vec<OptionalDictionary>,
}

pub fn extra_dict_cache_dir(paths: &AppPaths) -> PathBuf {
    paths.state.join("extra-dicts")
}

fn table_file(root: &Path, table: &str) -> Option<PathBuf> {
    let table = table.trim().trim_matches('"').replace('\\', "/");
    if table.is_empty() {
        return None;
    }
    let rel = if table.ends_with(".dict.yaml") {
        table
    } else {
        format!("{table}.dict.yaml")
    };
    for candidate in [root.join(&rel), root.join("dicts").join(&rel)] {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn table_file_name(table: &str) -> String {
    let table = table.trim().trim_matches('"').replace('\\', "/");
    let leaf = table.rsplit('/').next().unwrap_or(&table).to_string();
    if leaf.ends_with(".dict.yaml") {
        leaf
    } else {
        format!("{leaf}.dict.yaml")
    }
}

fn table_relative_path(table: &str) -> String {
    let table = table.trim().trim_matches('"').replace('\\', "/");
    if table.ends_with(".dict.yaml") {
        table
    } else {
        format!("{table}.dict.yaml")
    }
}

fn id_from_table(table: &str) -> String {
    let leaf = table.trim().trim_matches('"').rsplit('/').next().unwrap_or(table);
    let base = leaf.strip_suffix(".dict.yaml").unwrap_or(leaf);
    base.strip_suffix(".pro")
        .or_else(|| base.strip_suffix(".lite"))
        .unwrap_or(base)
        .to_string()
}

fn read_yaml(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).at(path)?;
    serde_yaml_ng::from_str(&text).map_err(|e| ImeeError::Yaml {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

fn schema_dictionary_name(root: &Path, schema_id: &str) -> String {
    let candidates = [
        root.join(format!("{schema_id}.schema.yaml")),
        root.join("build").join(format!("{schema_id}.schema.yaml")),
    ];
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        if let Ok(value) = read_yaml(&path) {
            if let Some(name) = value
                .get("translator")
                .and_then(|v| v.get("dictionary"))
                .and_then(Value::as_str)
            {
                if !name.trim().is_empty() {
                    return name.trim().to_string();
                }
            }
        }
    }
    schema_id.to_string()
}

fn main_dictionary_file(root: &Path, dictionary: &str) -> Option<PathBuf> {
    if let Some(path) = table_file(root, dictionary) {
        return Some(path);
    }
    let direct = [
        root.join(format!("{dictionary}.dict.yaml")),
        root.join("dicts").join(format!("{dictionary}.dict.yaml")),
    ];
    direct.into_iter().find(|path| path.is_file())
}

fn active_import_tables(value: &Value) -> Vec<String> {
    value
        .get("import_tables")
        .and_then(Value::as_sequence)
        .map(|seq| {
            seq.iter()
                .filter_map(|item| item.as_str())
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn valid_table_token(token: &str) -> bool {
    !token.is_empty()
        && token.contains('/')
        && !token.contains(':')
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
}

fn commented_tables(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(after_hash) = trimmed.strip_prefix('#') else {
            continue;
        };
        let after_dash = after_hash.trim_start();
        let Some(rest) = after_dash.strip_prefix('-') else {
            continue;
        };
        let rest = rest.trim_start();
        let token = rest.split_whitespace().next().unwrap_or("");
        if !valid_table_token(token) {
            continue;
        }
        let after_token = rest[token.len()..].trim();
        let label = after_token
            .trim_start_matches('#')
            .trim()
            .trim_end_matches("--")
            .trim()
            .to_string();
        out.push((token.to_string(), label));
    }
    out
}

fn is_wanxiang_main_dictionary(dictionary: &str) -> bool {
    matches!(
        dictionary,
        "wanxiang" | "wanxiang_pro" | "wanxiang_lite" | "wanxiang_pure"
    )
}

fn schema_variant_suffix(active_tables: &[String]) -> &'static str {
    if active_tables.iter().any(|table| table.ends_with(".pro")) {
        ".pro"
    } else if active_tables.iter().any(|table| table.ends_with(".lite")) {
        ".lite"
    } else {
        ""
    }
}

/// Scan one schema and its main dictionary YAML to produce the control-panel
/// dictionary model. This is read-only and intentionally does not download.
pub fn scan_schema_dictionaries(
    root: &Path,
    schema_id: &str,
    extra_cache_dir: &Path,
) -> Result<SchemaDictionaries> {
    let dictionary = schema_dictionary_name(root, schema_id);
    let Some(main_path) = main_dictionary_file(root, &dictionary) else {
        return Ok(SchemaDictionaries {
            schema_id: schema_id.to_string(),
            dictionary,
            ..Default::default()
        });
    };
    let text = std::fs::read_to_string(&main_path).at(&main_path)?;
    let value: Value = serde_yaml_ng::from_str(&text).map_err(|e| ImeeError::Yaml {
        path: main_path.clone(),
        message: e.to_string(),
    })?;
    let active_tables = active_import_tables(&value);
    let suffix = schema_variant_suffix(&active_tables);
    let is_wanxiang_main = is_wanxiang_main_dictionary(&dictionary);
    let mut optional = Vec::new();
    let mut seen_tables = BTreeSet::new();
    let mut seen_ids = BTreeSet::new();

    if is_wanxiang_main {
        for spec in EXTRA_DICTS {
            let table = format!("dicts/{}{}", spec.id, suffix);
            let file_name = table_file_name(&table);
            let source_active = active_tables
                .iter()
                .any(|item| item.eq_ignore_ascii_case(&table));
            let available = table_file(root, &table).is_some()
                || extra_cache_dir.join(&file_name).is_file();
            seen_tables.insert(table.to_ascii_lowercase());
            seen_ids.insert(spec.id.to_string());
            optional.push(OptionalDictionary {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                table,
                file_name,
                source_active,
                available,
                downloadable: true,
            });
        }
    }

    for (table, comment_label) in commented_tables(&text) {
        let id = id_from_table(&table);
        let table_key = table.to_ascii_lowercase();
        if seen_tables.contains(&table_key) || seen_ids.contains(&id) {
            continue;
        }
        let file_name = table_file_name(&table);
        let source_active = active_tables
            .iter()
            .any(|item| item.eq_ignore_ascii_case(&table));
        let available = table_file(root, &table).is_some()
            || extra_cache_dir.join(&file_name).is_file();
        let spec = EXTRA_DICTS.iter().find(|spec| spec.id == id);
        seen_tables.insert(table_key);
        seen_ids.insert(id.clone());
        optional.push(OptionalDictionary {
            label: if !comment_label.is_empty() {
                comment_label
            } else {
                spec.map(|s| s.label.to_string()).unwrap_or_else(|| id.clone())
            },
            id,
            table,
            file_name,
            source_active,
            available,
            downloadable: spec.is_some(),
        });
    }

    let optional_tables: BTreeSet<String> = optional
        .iter()
        .map(|entry| entry.table.to_ascii_lowercase())
        .collect();
    let optional_ids: BTreeSet<String> = optional.iter().map(|entry| entry.id.clone()).collect();
    let mut core = Vec::new();
    for table in &active_tables {
        if optional_tables.contains(&table.to_ascii_lowercase()) {
            continue;
        }
        let id = id_from_table(table);
        if optional_ids.contains(&id) && is_wanxiang_main {
            continue;
        }
        core.push(DictionaryItem {
            label: table
                .rsplit('/')
                .next()
                .unwrap_or(table)
                .trim_end_matches(".dict.yaml")
                .to_string(),
            id,
            table: table.clone(),
            file_name: table_file_name(table),
        });
    }
    Ok(SchemaDictionaries {
        schema_id: schema_id.to_string(),
        dictionary,
        core,
        optional,
    })
}

/// Resolve the selected optional dictionary ids for one schema. If the user
/// has never chosen for this schema, inherit the source's active optional imports.
pub fn selected_dictionary_ids(scan: &SchemaDictionaries, settings: &Settings) -> Vec<String> {
    if let Some(selected) = settings.enabled_dictionaries.get(&scan.schema_id) {
        let mut out = Vec::new();
        for item in selected {
            if scan.optional.iter().any(|entry| &entry.id == item) && !out.contains(item) {
                out.push(item.clone());
            }
        }
        out
    } else {
        scan.optional
            .iter()
            .filter(|entry| entry.source_active)
            .map(|entry| entry.id.clone())
            .collect()
    }
}

fn split_aux(segment: &str) -> (&str, Option<&str>) {
    let mut split_at = None;
    for (index, ch) in segment.char_indices() {
        if ch == ';' || ch == '[' {
            split_at = Some((index, ch));
            break;
        }
    }
    match split_at {
        Some((index, ';')) => (&segment[..index], Some(segment[index + 1..].trim())),
        Some((index, '[')) => (&segment[..index], Some(segment[index + 1..].trim())),
        _ => (segment, None),
    }
}

fn is_cjk(ch: char) -> bool {
    let code = ch as u32;
    matches!(
        code,
        0x3007
            | 0x2E80..=0x2EFF
            | 0x2F00..=0x2FDF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0x20000..=0x3347F
    )
}

fn parse_aux_metadata(text: &str) -> BTreeMap<char, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let Some(word) = parts.next() else { continue };
        let Some(encoded) = parts.next() else {
            continue;
        };
        let mut chars = word.chars();
        let Some(ch) = chars.next() else { continue };
        if chars.next().is_some() {
            continue;
        }
        let (_, aux) = split_aux(encoded);
        let value = aux.unwrap_or(encoded).trim();
        map.insert(ch, if value == ";" { String::new() } else { value.to_string() });
    }
    map
}

fn aux_for_char(ch: char, aux_map: &BTreeMap<char, String>) -> String {
    if is_cjk(ch) {
        aux_map.get(&ch).cloned().unwrap_or_default()
    } else {
        String::new()
    }
}

fn aligned_aux(
    word: &str,
    raw_segments: &[String],
    aux_map: &BTreeMap<char, String>,
) -> Option<Vec<String>> {
    if raw_segments.is_empty() {
        return Some(Vec::new());
    }
    let visible: Vec<char> = word.chars().filter(|ch| !ch.is_whitespace()).collect();
    let han: Vec<char> = word.chars().filter(|ch| is_cjk(*ch)).collect();
    if raw_segments.len() == visible.len() {
        return Some(
            visible
                .into_iter()
                .map(|ch| aux_for_char(ch, aux_map))
                .collect(),
        );
    }
    if raw_segments.len() == han.len() {
        return Some(
            han.into_iter()
                .map(|ch| aux_for_char(ch, aux_map))
                .collect(),
        );
    }
    // Conservative fallback for mixed words: only align when the visible
    // non-space characters line up one-to-one with the syllables. Leaving a
    // line without auxiliary codes is safer than assigning the wrong code.
    None
}

fn transform_extra_dictionary(
    raw: &str,
    id: &str,
    suffix: &str,
    aux_map: &BTreeMap<char, String>,
) -> Result<String> {
    let mut out = String::with_capacity(raw.len() + raw.len() / 8);
    let variant_name = format!("{id}{suffix}");
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push('\n');
            continue;
        }
        if line.starts_with('#') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if trimmed == "---" || trimmed.starts_with("version:") || trimmed.starts_with("sort:") || trimmed == "..." {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if trimmed.starts_with("name:") {
            out.push_str(&format!("name: {variant_name}\n"));
            continue;
        }
        if suffix != ".lite" && suffix != ".pro" {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut cols: Vec<String> = line.split('\t').map(str::to_string).collect();
        if cols.len() == 1 {
            cols.push(String::new());
        }
        if cols.len() == 2 && cols[1].trim().chars().all(|ch| ch.is_ascii_digit()) && !cols[1].trim().is_empty() {
            out.push_str(&cols.join("\t"));
            out.push('\n');
            continue;
        }
        let word = cols[0].clone();
        let raw_parts: Vec<String> = cols
            .get(1)
            .map(|value| value.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();
        if suffix == ".lite" {
            let stripped = raw_parts
                .iter()
                .map(|part| strip_lite_tones(&split_aux(part).0))
                .collect::<Vec<_>>()
                .join(" ");
            if cols.len() >= 2 {
                cols[1] = stripped;
            }
            out.push_str(&cols.join("\t"));
            out.push('\n');
            continue;
        }
        // Pro: append the shape auxiliary code to every syllable.
        let roots: Vec<String> = raw_parts
            .iter()
            .map(|part| split_aux(part).0.to_string())
            .collect();
        let Some(aux) = aligned_aux(&word, &roots, aux_map) else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let merged: Vec<String> = roots
            .iter()
            .enumerate()
            .map(|(index, root)| format!("{root};{}", aux.get(index).cloned().unwrap_or_default()))
            .collect();
        if cols.len() >= 2 {
            cols[1] = merged.join(" ");
        }
        out.push_str(&cols.join("\t"));
        out.push('\n');
    }
    Ok(out)
}

fn strip_lite_tones(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'ā' | 'á' | 'ǎ' | 'à' => out.push('a'),
            'ē' | 'é' | 'ě' | 'è' => out.push('e'),
            'ī' | 'í' | 'ǐ' | 'ì' => out.push('i'),
            'ō' | 'ó' | 'ǒ' | 'ò' => out.push('o'),
            'ū' | 'ú' | 'ǔ' | 'ù' => out.push('u'),
            'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => out.push('v'),
            'ḿ' => out.push_str("me"),
            'ń' | 'ň' | 'ǹ' => out.push_str("en"),
            other => out.push(other),
        }
    }
    out
}

fn aux_map_from_workspace(workspace: &Path) -> Result<BTreeMap<char, String>> {
    let candidates = [
        workspace.join("dicts").join("zi.pro.dict.yaml"),
        workspace.join("zi.pro.dict.yaml"),
    ];
    let Some(path) = candidates.into_iter().find(|path| path.is_file()) else {
        return Err(ImeeError::Other(
            "Pro 附加词库需要 zi.pro.dict.yaml 来刷新辅助码，但当前工作区找不到该文件".into(),
        ));
    };
    let text = std::fs::read_to_string(&path).at(&path)?;
    Ok(parse_aux_metadata(&text))
}

fn valid_extra_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Ensure one optional dictionary is available in Imee's cache, downloading
/// and converting it from the official data repository when necessary.
pub fn ensure_optional_dictionary(
    paths: &AppPaths,
    workspace: &Path,
    entry: &OptionalDictionary,
) -> Result<PathBuf> {
    if !valid_extra_id(&entry.id) {
        return Err(ImeeError::Other(format!(
            "不支持的附加词库标识：{}",
            entry.id
        )));
    }
    let cache_dir = extra_dict_cache_dir(paths);
    std::fs::create_dir_all(&cache_dir).at(&cache_dir)?;
    let target = cache_dir.join(&entry.file_name);
    if target.is_file() && std::fs::metadata(&target).map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(target);
    }
    let raw_path = cache_dir.join(format!("{}.source.dict.yaml", entry.id));
    if !raw_path.is_file() {
        let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
        let url = format!("{EXTRA_DICT_BASE_URL}{}.dict.yaml", entry.id);
        crate::upstream::run_download(curl, &url, &raw_path, "120")?;
    }
    let raw = std::fs::read_to_string(&raw_path).at(&raw_path)?;
    if raw.trim().is_empty() || !raw.contains("name:") {
        let _ = std::fs::remove_file(&raw_path);
        return Err(ImeeError::Other(format!(
            "官方附加词库 {} 内容无效",
            entry.id
        )));
    }
    let suffix = if entry.table.ends_with(".pro") {
        ".pro"
    } else if entry.table.ends_with(".lite") {
        ".lite"
    } else {
        ""
    };
    let aux_map = if suffix == ".pro" {
        aux_map_from_workspace(workspace)?
    } else {
        BTreeMap::new()
    };
    let transformed = transform_extra_dictionary(&raw, &entry.id, suffix, &aux_map)?;
    let temp = target.with_extension("imee-new");
    std::fs::write(&temp, transformed).at(&temp)?;
    if target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    std::fs::rename(&temp, &target).at(&target)?;
    Ok(target)
}

fn write_workspace_file(dest: &Path, content: &str) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).at(parent)?;
    }
    let temp = dest.with_extension(format!("imee-overlay-{}", std::process::id()));
    std::fs::write(&temp, content).at(&temp)?;
    if dest.exists() {
        // The mirrored file may be a hardlink to the read-only source. Removing
        // the workspace name only unlinks it; source remains untouched.
        std::fs::remove_file(dest).at(dest)?;
    }
    std::fs::rename(&temp, dest).at(dest)?;
    Ok(())
}

fn overlay_main_dictionary(
    workspace: &Path,
    scan: &SchemaDictionaries,
    selected_ids: &[String],
) -> Result<bool> {
    let Some(main_path) = main_dictionary_file(workspace, &scan.dictionary) else {
        return Ok(false);
    };
    let value = read_yaml(&main_path)?;
    let original = active_import_tables(&value);
    let selected: BTreeSet<String> = selected_ids.iter().cloned().collect();
    let optional_by_table: BTreeMap<String, &OptionalDictionary> = scan
        .optional
        .iter()
        .map(|entry| (entry.table.to_ascii_lowercase(), entry))
        .collect();
    let mut desired = Vec::new();
    for table in &original {
        let optional = optional_by_table.get(&table.to_ascii_lowercase());
        if let Some(entry) = optional {
            if !selected.contains(&entry.id) {
                continue;
            }
        }
        if !desired.iter().any(|item: &String| item.eq_ignore_ascii_case(table)) {
            desired.push(table.clone());
        }
    }
    for entry in &scan.optional {
        if selected.contains(&entry.id)
            && !desired
                .iter()
                .any(|item: &String| item.eq_ignore_ascii_case(&entry.table))
        {
            desired.push(entry.table.clone());
        }
    }
    if desired == original {
        return Ok(false);
    }
    let mut root = value;
    let map = root.as_mapping_mut().ok_or_else(|| {
        ImeeError::Other(format!("{} 顶层不是映射", main_path.display()))
    })?;
    map.insert(
        Value::String("import_tables".into()),
        Value::Sequence(
            desired
                .iter()
                .map(|table| Value::String(table.clone()))
                .collect(),
        ),
    );
    let body = serde_yaml_ng::to_string(&root)
        .map_err(|e| ImeeError::Other(format!("无法序列化词库覆盖 {}: {e}", main_path.display())))?;
    write_workspace_file(&main_path, &body)?;
    Ok(true)
}

/// Apply persisted optional dictionary selections to the mirrored workspace.
/// Returns the list of schemas whose workspace dictionary was overlaid.
pub fn apply_selected_dictionaries(
    paths: &AppPaths,
    workspace: &Path,
    enabled_schemas: &[String],
    settings: &Settings,
) -> Result<Vec<String>> {
    let cache_dir = extra_dict_cache_dir(paths);
    let mut overlaid = Vec::new();
    for schema_id in enabled_schemas {
        let Ok(scan) = scan_schema_dictionaries(workspace, schema_id, &cache_dir) else {
            continue;
        };
        if scan.optional.is_empty() {
            continue;
        }
        let selected = selected_dictionary_ids(&scan, settings);
        for id in &selected {
            let Some(entry) = scan.optional.iter().find(|entry| &entry.id == id) else {
                continue;
            };
            let rel = table_relative_path(&entry.table);
            let dest = workspace.join(&rel);
            if !dest.is_file() {
                let cached = ensure_optional_dictionary(paths, workspace, entry)?;
                if let Some(parent) = dest.parent() {
                    std::fs::create_dir_all(parent).at(parent)?;
                }
                if dest.exists() {
                    let _ = std::fs::remove_file(&dest);
                }
                std::fs::copy(&cached, &dest).at(&dest)?;
            }
        }
        if overlay_main_dictionary(workspace, &scan, &selected)? {
            overlaid.push(schema_id.clone());
        }
    }
    Ok(overlaid)
}

pub fn catalog_label(id: &str) -> Option<&'static str> {
    EXTRA_DICTS.iter().find(|spec| spec.id == id).map(|spec| spec.label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn source_fixture(dir: &Path) {
        write(
            &dir.join("wanxiang_pro.schema.yaml"),
            "schema:\n  schema_id: wanxiang_pro\ntranslator:\n  dictionary: wanxiang_pro\n",
        );
        write(
            &dir.join("wanxiang_pro.dict.yaml"),
            "name: wanxiang_pro\nversion: \"LTS\"\nimport_tables:\n  - dicts/zi.pro\n  - dicts/jichu.pro\n  #- dicts/wuzhong.pro       #物种多样性\n",
        );
        write(
            &dir.join("dicts/zi.pro.dict.yaml"),
            "name: zi\n...\n物\twù;nw\t100\n种\tzhǒng;hv\t100\n",
        );
        write(&dir.join("dicts/jichu.pro.dict.yaml"), "name: jichu\n...\n物种\twù;nw zhǒng;hv\t20\n");
    }

    #[test]
    fn scans_commented_and_catalog_optional_dictionaries() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        source_fixture(&source);
        let cache = temp.path().join("cache");
        let scan = scan_schema_dictionaries(&source, "wanxiang_pro", &cache).unwrap();
        assert_eq!(scan.dictionary, "wanxiang_pro");
        assert_eq!(scan.core.len(), 2);
        assert!(scan.core.iter().any(|item| item.id == "zi"));
        let wuzhong = scan
            .optional
            .iter()
            .find(|item| item.id == "wuzhong")
            .unwrap();
        assert_eq!(wuzhong.table, "dicts/wuzhong.pro");
        assert_eq!(wuzhong.label, "物种多样性 / 动植物名称");
        assert!(!wuzhong.source_active);
        assert!(!wuzhong.available);
        assert!(wuzhong.downloadable);
    }

    #[test]
    fn pro_dictionary_conversion_appends_official_aux_codes() {
        let raw = "name: wuzhong\n---\n物种\twù zhǒng\t50\n阿魏\tā wèi\t20\n";
        let aux = parse_aux_metadata("物\twù;nw\t10\n种\tzhǒng;hv\t10\n阿\tā;ek\t10\n魏\twèi;bb\t10\n");
        let out = transform_extra_dictionary(raw, "wuzhong", ".pro", &aux).unwrap();
        assert!(out.contains("name: wuzhong.pro"));
        assert!(out.contains("物种\twù;nw zhǒng;hv\t50"));
        assert!(out.contains("阿魏\tā;ek wèi;bb\t20"));
    }

    #[test]
    fn workspace_overlay_adds_selected_dictionary_without_touching_source() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        source_fixture(&source);
        let home = temp.path().join("home");
        let paths = AppPaths::new(&home);
        paths.ensure_dirs().unwrap();
        write(
            &paths.state.join("extra-dicts/wuzhong.pro.dict.yaml"),
            "name: wuzhong.pro\n...\n物种\twù;nw zhǒng;hv\t50\n",
        );
        let workspace = temp.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        // Simulate mirror hardlinks: the main dictionary must still be
        // overlayed without writing through the link into the source.
        std::fs::create_dir_all(workspace.join("dicts")).unwrap();
        std::fs::copy(
            source.join("wanxiang_pro.schema.yaml"),
            workspace.join("wanxiang_pro.schema.yaml"),
        )
        .unwrap();
        std::fs::hard_link(
            source.join("wanxiang_pro.dict.yaml"),
            workspace.join("wanxiang_pro.dict.yaml"),
        )
        .unwrap();
        for name in ["zi.pro.dict.yaml", "jichu.pro.dict.yaml"] {
            std::fs::copy(source.join("dicts").join(name), workspace.join("dicts").join(name)).unwrap();
        }
        let mut settings = Settings::default();
        settings
            .enabled_dictionaries
            .insert("wanxiang_pro".into(), vec!["wuzhong".into()]);
        let overlaid = apply_selected_dictionaries(
            &paths,
            &workspace,
            &["wanxiang_pro".to_string()],
            &settings,
        )
        .unwrap();
        assert_eq!(overlaid, vec!["wanxiang_pro"]);
        let workspace_main =
            std::fs::read_to_string(workspace.join("wanxiang_pro.dict.yaml")).unwrap();
        assert!(workspace_main.contains("dicts/wuzhong.pro"));
        let workspace_extra = workspace.join("dicts/wuzhong.pro.dict.yaml");
        assert!(workspace_extra.is_file());
        let source_main = std::fs::read_to_string(source.join("wanxiang_pro.dict.yaml")).unwrap();
        assert!(!source_main.contains("  - dicts/wuzhong.pro"));
    }
}
