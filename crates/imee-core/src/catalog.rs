//! YAML → menu catalog.
//!
//! Rime schemas declare their own switches (states and option groups). Wanxiang
//! Pro exposes more than a dozen of them. We read those declarations and the
//! compiled schema produced by librime, then present them as a real, live menu.

use crate::error::{ImeeError, IoContext, Result};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwitchInfo {
    /// Single-option switches expose their option name here.
    pub name: Option<String>,
    /// Mutually exclusive option group (one option is true at a time).
    #[serde(default)]
    pub options: Vec<String>,
    /// Human labels, parallel to `[off, on]` or to `options`.
    #[serde(default)]
    pub states: Vec<String>,
    #[serde(default)]
    pub reset: Option<usize>,
}

impl SwitchInfo {
    pub fn labels(&self) -> Vec<String> {
        let expected = if self.options.is_empty() {
            2
        } else {
            self.options.len()
        };
        let mut out = self.states.clone();
        if out.is_empty() {
            out = if self.options.is_empty() {
                match &self.name {
                    Some(name) => vec![format!("{name}: 关"), format!("{name}: 开")],
                    None => vec![String::new(); expected],
                }
            } else {
                self.options.clone()
            };
        }
        out.resize(expected, String::new());
        out.truncate(expected);
        out
    }

    pub fn id(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.options.join("|"))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SchemaInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub switches: Vec<SwitchInfo>,
    /// Canonical switch id -> native Rime toggle shortcut declared by
    /// `key_binder.bindings` in the effective schema.
    #[serde(default)]
    pub shortcuts: BTreeMap<String, String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// "primary" for user-facing schemas, "component" for schemas also used as dependencies.
    #[serde(default)]
    pub role: String,
    /// Where metadata came from: "compiled" after deployment, otherwise "source".
    #[serde(default)]
    pub source: String,
}

impl SchemaInfo {
    pub fn summary(&self) -> String {
        self.description
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("")
            .to_string()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub schemas: Vec<SchemaInfo>,
    /// Schema order enabled by the source configuration (before Imee overrides).
    pub default_enabled: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl Catalog {
    pub fn find(&self, id: &str) -> Option<&SchemaInfo> {
        self.schemas.iter().find(|s| s.id == id)
    }

    pub fn switches(&self, id: &str) -> &[SwitchInfo] {
        self.find(id).map(|s| s.switches.as_slice()).unwrap_or(&[])
    }

    pub fn primary(&self) -> Vec<&SchemaInfo> {
        self.schemas
            .iter()
            .filter(|s| s.role == "primary")
            .collect()
    }

    pub fn components(&self) -> Vec<&SchemaInfo> {
        self.schemas
            .iter()
            .filter(|s| s.role != "primary")
            .collect()
    }
}

fn read_yaml(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).at(path)?;
    serde_yaml_ng::from_str(&text).map_err(|e| ImeeError::Yaml {
        path: path.to_path_buf(),
        message: e.to_string(),
    })
}

fn key<'a>(map: &'a Mapping, name: &str) -> Option<&'a Value> {
    map.get(Value::String(name.to_string()))
}

fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn string_list(value: &Value) -> Vec<String> {
    value
        .as_sequence()
        .map(|seq| seq.iter().filter_map(scalar_string).collect())
        .unwrap_or_default()
}

fn parse_switches(root: &Mapping) -> Vec<SwitchInfo> {
    let Some(Value::Sequence(items)) = key(root, "switches") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Some(map) = item.as_mapping() else {
            continue;
        };
        let name = key(map, "name").and_then(scalar_string);
        let options = key(map, "options").map(string_list).unwrap_or_default();
        if name.is_none() && options.is_empty() {
            continue;
        }
        let states = key(map, "states").map(string_list).unwrap_or_default();
        let reset = match key(map, "reset") {
            Some(Value::Number(n)) => n.as_u64().map(|v| v as usize),
            Some(Value::Bool(b)) => Some(usize::from(*b)),
            _ => None,
        };
        let mut sw = SwitchInfo {
            name,
            options,
            states,
            reset,
        };
        let labels = sw.labels();
        sw.states = labels;
        out.push(sw);
    }
    out
}

fn parse_schema(root: &Mapping) -> Option<SchemaInfo> {
    let schema = key(root, "schema")?.as_mapping()?;
    let id = key(schema, "schema_id").and_then(scalar_string)?;
    let name = key(schema, "name")
        .and_then(scalar_string)
        .unwrap_or_else(|| id.clone());
    let version = key(schema, "version")
        .and_then(scalar_string)
        .unwrap_or_default();
    let description = key(schema, "description")
        .and_then(scalar_string)
        .unwrap_or_default();
    let dependencies = key(schema, "dependencies")
        .map(string_list)
        .unwrap_or_default();
    let switches = parse_switches(root);
    let shortcuts = parse_shortcuts(root, &switches);
    Some(SchemaInfo {
        id,
        name,
        version,
        description,
        switches,
        shortcuts,
        dependencies,
        role: "primary".into(),
        source: "source".into(),
    })
}

/// Turn an ibus/Rime key sequence into a compact label suitable for the menu.
pub fn friendly_shortcut(accept: &str) -> String {
    accept
        .split('+')
        .map(|part| match part.trim() {
            "Control" => "Ctrl".to_string(),
            "grave" => "`".to_string(),
            other if other.len() == 1 => other.to_uppercase(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Wanxiang binds many options in `key_binder.bindings`, e.g.
/// `{when: has_menu, accept: Control+t, toggle: super_tips}`. Those are real
/// Rime shortcuts; associate them with the generated switch rows so the menu
/// can teach them and Imee can persist the resulting option changes.
fn parse_shortcuts(root: &Mapping, switches: &[SwitchInfo]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(binder) = key(root, "key_binder").and_then(Value::as_mapping) else {
        return out;
    };
    let Some(bindings) = key(binder, "bindings").and_then(Value::as_sequence) else {
        return out;
    };
    for binding in bindings {
        let Some(map) = binding.as_mapping() else {
            continue;
        };
        let Some(toggle) = key(map, "toggle").and_then(scalar_string) else {
            continue;
        };
        let Some(accept) = key(map, "accept").and_then(scalar_string) else {
            continue;
        };
        if let Some(sw) = switches
            .iter()
            .find(|sw| sw.name.as_deref() == Some(toggle.as_str()) || sw.options.contains(&toggle))
        {
            out.entry(sw.id())
                .or_insert_with(|| friendly_shortcut(&accept));
        }
    }
    out
}

fn parse_schema_file(path: &Path) -> Result<Option<SchemaInfo>> {
    let value = read_yaml(path)?;
    let Some(root) = value.as_mapping() else {
        return Ok(None);
    };
    Ok(parse_schema(root))
}

fn schema_list_from(root: &Mapping, key_path: &str) -> Vec<String> {
    let Some(Value::Sequence(items)) = key(root, key_path) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let map = item.as_mapping()?;
            key(map, "schema").and_then(scalar_string)
        })
        .collect()
}

/// Read source schemas, preferring librime's compiled schema (which already has
/// `__patch`, `__include` and `.custom.yaml` overlays applied) for menu labels.
pub fn build_catalog(workspace: &Path) -> Result<Catalog> {
    let mut warnings = Vec::new();
    let mut schemas: BTreeMap<String, SchemaInfo> = BTreeMap::new();
    let entries = std::fs::read_dir(workspace).at(workspace)?;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !file_name.ends_with(".schema.yaml") {
            continue;
        }
        let raw = match parse_schema_file(&path) {
            Ok(Some(schema)) => schema,
            Ok(None) => {
                warnings.push(format!("{file_name} 缺少 schema.schema_id，已忽略"));
                continue;
            }
            Err(e) => {
                warnings.push(format!("{file_name}: {e}"));
                continue;
            }
        };
        let mut effective = raw.clone();
        let compiled_path = workspace.join("build").join(file_name);
        if compiled_path.is_file() {
            match parse_schema_file(&compiled_path) {
                Ok(Some(compiled)) if compiled.id == raw.id => {
                    effective.name = compiled.name;
                    effective.version = compiled.version;
                    effective.description = compiled.description;
                    // Only take librime's switch list when it is non-empty; an
                    // empty compiled list means the schema genuinely has none.
                    effective.switches = compiled.switches;
                    effective.shortcuts = compiled.shortcuts;
                    effective.source = "compiled".into();
                }
                Ok(_) => {}
                Err(e) => warnings.push(format!("编译结果 {file_name}: {e}")),
            }
        }
        schemas.insert(
            raw.id.clone(),
            SchemaInfo {
                dependencies: raw.dependencies.clone(),
                role: raw.role.clone(),
                ..effective
            },
        );
    }

    // Dependencies may be declared after their target due to file ordering.
    let dependency_ids: BTreeSet<String> = schemas
        .values()
        .flat_map(|s| s.dependencies.iter().cloned())
        .collect();
    for schema in schemas.values_mut() {
        if dependency_ids.contains(&schema.id) {
            schema.role = "component".into();
        }
    }

    // Effective schema_list = default.yaml overlaid by default.custom.yaml's patch.
    let mut enabled = Vec::new();
    let default_path = workspace.join("default.yaml");
    if default_path.is_file() {
        if let Ok(value) = read_yaml(&default_path) {
            if let Some(root) = value.as_mapping() {
                enabled = schema_list_from(root, "schema_list");
            }
        }
    }
    let custom_path = workspace.join("default.custom.yaml");
    if custom_path.is_file() {
        if let Ok(value) = read_yaml(&custom_path) {
            if let Some(root) = value.as_mapping() {
                if let Some(patch) = key(root, "patch").and_then(Value::as_mapping) {
                    let patched = schema_list_from(patch, "schema_list");
                    if !patched.is_empty() {
                        enabled = patched;
                    }
                }
            }
        }
    }
    enabled.retain(|id| schemas.contains_key(id));
    if enabled.is_empty() {
        if let Some(first) = schemas
            .values()
            .find(|s| s.role == "primary")
            .or_else(|| schemas.values().next())
        {
            enabled.push(first.id.clone());
        }
    }
    let mut ordered: Vec<SchemaInfo> = schemas.into_values().collect();
    ordered.sort_by(|a, b| {
        let rank = |s: &SchemaInfo| if s.role == "primary" { 0 } else { 1 };
        rank(a).cmp(&rank(b)).then_with(|| a.id.cmp(&b.id))
    });
    Ok(Catalog {
        schemas: ordered,
        default_enabled: enabled,
        warnings,
    })
}

pub fn load_catalog(workspace: &Path) -> Result<Catalog> {
    build_catalog(workspace)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatchReport {
    pub path: PathBuf,
    pub schema_list: Vec<String>,
}

fn mapping_mut<'a>(parent: &'a mut Mapping, name: &str) -> &'a mut Mapping {
    let k = Value::String(name.to_string());
    if !matches!(parent.get(&k), Some(Value::Mapping(_))) {
        parent.insert(k.clone(), Value::Mapping(Mapping::new()));
    }
    match parent.get_mut(&k) {
        Some(Value::Mapping(m)) => m,
        _ => unreachable!(),
    }
}

/// Persist the enabled schema order as a Rime patch. We touch only
/// `patch.schema_list`; every other user patch in the file is preserved.
pub fn write_schema_patch(workspace: &Path, enabled: &[String]) -> Result<PatchReport> {
    write_rime_patch(workspace, enabled, false)
}

/// Write both the enabled schema order and Imee-owned general input behavior.
/// `capslock_switches_ime` maps to Rime's `good_old_caps_lock: false`; the
/// opposite traditional uppercase-only behavior maps to `true`.
pub fn write_rime_patch(
    workspace: &Path,
    enabled: &[String],
    capslock_switches_ime: bool,
) -> Result<PatchReport> {
    let path = workspace.join("default.custom.yaml");
    let mut root: Value = if path.is_file() {
        let text = std::fs::read_to_string(&path).at(&path)?;
        if text.trim().is_empty() {
            Value::Mapping(Mapping::new())
        } else {
            serde_yaml_ng::from_str(&text).map_err(|e| ImeeError::Yaml {
                path: path.clone(),
                message: e.to_string(),
            })?
        }
    } else {
        Value::Mapping(Mapping::new())
    };
    let root_map = root.as_mapping_mut().ok_or_else(|| {
        ImeeError::Config(format!(
            "{} 的顶层不是映射，无法写入方案列表。",
            path.display()
        ))
    })?;
    let patch = mapping_mut(root_map, "patch");
    let list: Vec<Value> = enabled
        .iter()
        .map(|id| {
            let mut m = Mapping::new();
            m.insert(Value::String("schema".into()), Value::String(id.clone()));
            Value::Mapping(m)
        })
        .collect();
    patch.insert(Value::String("schema_list".into()), Value::Sequence(list));
    patch.insert(
        Value::String("ascii_composer/good_old_caps_lock".into()),
        Value::Bool(!capslock_switches_ime),
    );
    let body = serde_yaml_ng::to_string(&root)
        .map_err(|e| ImeeError::Config(format!("无法序列化 {}: {e}", path.display())))?;
    let header = "# Managed by Imee: patch.schema_list and ascii_composer/good_old_caps_lock are generated; other entries are preserved.\n";
    std::fs::write(&path, format!("{header}{body}")).at(&path)?;
    Ok(PatchReport {
        path,
        schema_list: enabled.to_vec(),
    })
}

/// Extract the generated labels for an option as librime itself would show them.
pub fn describe_switch(sw: &SwitchInfo) -> String {
    sw.labels().join(" / ")
}
