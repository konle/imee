//! Imee's own durable layer for Rime/Wanxiang switch state.
//!
//! librime has `switcher/save_options`, but its coverage depends on whether a
//! switch has `reset:` and on the front-end lifecycle. Imee needs stronger
//! guarantees: whatever state the user chose with the panel or a YAML-defined
//! shortcut must survive switching to another input method, closing all TSF
//! sessions, and restarting the engine. This store is keyed by schema and
//! canonical switch id (binary option name or `a|b|c` group), and only records
//! explicit user actions or option changes caused by a processed key.

use crate::error::{ImeeError, IoContext, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OptionStore {
    #[serde(default = "format_version")]
    pub version: u32,
    /// schema id -> switch id -> active state index.
    #[serde(default)]
    pub schemas: BTreeMap<String, BTreeMap<String, usize>>,
    /// Last schema the user actively selected. Informational for diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_schema: Option<String>,
}

fn format_version() -> u32 {
    1
}

impl Default for OptionStore {
    fn default() -> Self {
        Self {
            version: 1,
            schemas: BTreeMap::new(),
            last_schema: None,
        }
    }
}

impl OptionStore {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).at(path)?;
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let mut store: Self = serde_json::from_str(&text)
            .map_err(|e| ImeeError::Config(format!("无法读取开关记忆 {}：{e}", path.display())))?;
        store.version = format_version();
        Ok(store)
    }

    /// Persist atomically (write sibling temp file then replace).
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| ImeeError::Config(format!("无法序列化开关记忆：{e}")))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, format!("{text}\n")).at(&tmp)?;
        std::fs::rename(&tmp, path).at(path)?;
        Ok(())
    }

    pub fn state(&self, schema: &str, switch_id: &str) -> Option<usize> {
        self.schemas
            .get(schema)
            .and_then(|m| m.get(switch_id))
            .copied()
    }

    /// Remember a canonical state; returns true when the persisted value changed.
    pub fn set(&mut self, schema: &str, switch_id: &str, state: usize) -> bool {
        let values = self.schemas.entry(schema.to_string()).or_default();
        match values.get(switch_id).copied() {
            Some(previous) if previous == state => false,
            _ => {
                values.insert(switch_id.to_string(), state);
                true
            }
        }
    }

    pub fn schema_count(&self, schema: &str) -> usize {
        self.schemas.get(schema).map(|m| m.len()).unwrap_or(0)
    }

    pub fn clear(&mut self, schema: Option<&str>) -> usize {
        match schema {
            Some(id) => self.schemas.remove(id).map(|m| m.len()).unwrap_or_default(),
            None => {
                let n = self.schemas.values().map(|m| m.len()).sum();
                self.schemas.clear();
                self.last_schema = None;
                n
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_values_are_reported() {
        let mut s = OptionStore::default();
        assert!(s.set("demo", "super_tips", 1));
        assert!(!s.set("demo", "super_tips", 1));
        assert!(s.set("demo", "s2s|s2t", 1));
        assert_eq!(s.state("demo", "super_tips"), Some(1));
        assert_eq!(s.state("other", "super_tips"), None);
        assert_eq!(s.schema_count("demo"), 2);
    }
}
