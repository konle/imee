//! End-to-end deployment: inspect → mirror → generate menus → librime compile → verify.

use crate::catalog::{Catalog, build_catalog};
use crate::config::{AppPaths, Settings};
use crate::engine::RimeEngine;
use crate::error::{ImeeError, IoContext, Result};
use crate::runtime::{RimeRuntime, detect_runtime, runtime_summary};
use crate::workspace::{MirrorReport, inspect_source, mirror_source};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProbeResult {
    pub schema_id: String,
    pub schema_name: String,
    pub sample_input: String,
    pub candidates: Vec<String>,
    pub comments: Vec<String>,
    pub option_labels: Vec<String>,
    pub lua_loaded: bool,
    pub version: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeployReport {
    pub success: bool,
    pub timestamp: u64,
    pub source: PathBuf,
    pub workspace: PathBuf,
    pub runtime: String,
    pub enabled_schemas: Vec<String>,
    pub mirror: MirrorReport,
    pub catalog: Catalog,
    pub probe: Option<ProbeResult>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub log_files: Vec<String>,
    pub duration_ms: u128,
}

#[derive(Clone, Debug, Default)]
pub struct DeployOptions {
    /// Override the configured source for this deployment.
    pub wanxiang_path: Option<PathBuf>,
    /// Override schema selection for this deployment.
    pub enabled_schemas: Option<Vec<String>>,
    /// Persist inspected source, enabled list, and auto-detected runtime choice.
    pub persist_settings: bool,
    /// Skip loading the engine after deploy (used by tests with synthetic dicts).
    pub skip_probe: bool,
}

fn recent_logs(logs: &Path, since: SystemTime) -> Vec<String> {
    let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(logs)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let p = entry.path();
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let modified = meta.modified().ok()?;
            if modified + std::time::Duration::from_secs(2) < since {
                return None;
            }
            Some((modified, p))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files
        .into_iter()
        .take(12)
        .map(|(_, p)| p.to_string_lossy().into_owned())
        .collect()
}

fn log_tail(files: &[String], max_lines: usize) -> Vec<String> {
    for file in files {
        if !file.to_ascii_lowercase().contains("error") && files.len() > 1 {
            // keep the list of error logs prominent but still allow reading all files
        }
        if let Ok(text) = std::fs::read_to_string(file) {
            let lines: Vec<&str> = text.lines().rev().take(max_lines).collect();
            if !lines.is_empty() {
                return lines.into_iter().rev().map(str::to_string).collect();
            }
        }
    }
    Vec::new()
}

/// Verify that librime can load the deployed schema and return real candidates.
pub fn probe_engine(
    runtime: &RimeRuntime,
    workspace: &Path,
    logs: &Path,
    catalog: &Catalog,
    enabled: &[String],
) -> Result<ProbeResult> {
    let engine = RimeEngine::start(runtime, workspace, logs)?;
    let session = engine.create_session()?;
    let mut result = ProbeResult {
        version: engine.version().to_string(),
        ..Default::default()
    };
    // The first enabled schema is the one Rime activates on a fresh session.
    let target = enabled.first().cloned().unwrap_or_default();
    let mut snapshot = engine.snapshot(session);
    if !target.is_empty() && snapshot.status.schema_id != target {
        engine.select_schema(session, &target)?;
        snapshot = engine.snapshot_with_switches(session, catalog.switches(&target));
    }
    let probe_input = if target.contains("english") {
        "hello"
    } else {
        "nihao"
    };
    let active_switches = catalog.switches(&snapshot.status.schema_id).to_vec();
    for ch in probe_input.chars() {
        let outcome = engine.process_key_with_switches(session, ch as i32, 0, &active_switches);
        snapshot = outcome.snapshot;
    }
    result.schema_id = snapshot.status.schema_id.clone();
    result.schema_name = snapshot.status.schema_name.clone();
    result.sample_input = probe_input.into();
    if let Some(menu) = &snapshot.menu {
        for c in menu.candidates.iter().take(6) {
            result.candidates.push(c.text.clone());
            result.comments.push(c.comment.clone());
        }
    }
    result.option_labels = snapshot
        .options
        .iter()
        .map(|o| {
            format!(
                "{}:{}",
                o.options
                    .first()
                    .or(o.name.as_ref())
                    .cloned()
                    .unwrap_or_default(),
                o.active_label
            )
        })
        .collect();
    // Wanxiang-specific Lua: its version_display translator answers "/wx".
    if catalog
        .find(&result.schema_id)
        .map(|s| s.id.starts_with("wanxiang"))
        .unwrap_or(false)
    {
        for _ in 0..8 {
            engine.process_key_with_switches(session, 0xFF08, 0, &active_switches);
        }
        let mut last = engine.snapshot_with_switches(session, &active_switches);
        for ch in "/wx".chars() {
            last = engine
                .process_key_with_switches(session, ch as i32, 0, &active_switches)
                .snapshot;
        }
        let lua_text = last
            .menu
            .as_ref()
            .map(|m| {
                m.candidates
                    .iter()
                    .map(|c| format!("{} {}", c.text, c.comment))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        result.lua_loaded = last.status.schema_id == snapshot.status.schema_id
            && (lua_text.contains("万象")
                || lua_text.contains("wanxiang")
                || lua_text.to_ascii_lowercase().contains("github"));
    }
    engine.destroy_session(session);
    if result.candidates.is_empty() {
        return Err(ImeeError::Rime(format!(
            "方案 {} 已编译，但试打「{}」没有产生候选。请检查词库、Lua 与语法模型是否完整；日志位于 {}。",
            result.schema_id,
            probe_input,
            logs.display()
        )));
    }
    if let Some(schema) = catalog.find(&result.schema_id) {
        if !schema.switches.is_empty() && result.option_labels.is_empty() {
            return Err(ImeeError::Rime(format!(
                "方案 {} 的开关菜单没有从 YAML 生成。",
                result.schema_id
            )));
        }
    }
    Ok(result)
}

/// Deploy using the configured Wanxiang directory. This is the single entry point
/// used by the CLI and settings app; it writes only inside Imee's own home.
pub fn deploy(
    paths: &AppPaths,
    settings: &mut Settings,
    options: &DeployOptions,
) -> Result<DeployReport> {
    let started = Instant::now();
    paths.ensure_dirs()?;
    let since = SystemTime::now() - std::time::Duration::from_secs(1);
    let source = options
        .wanxiang_path
        .clone()
        .or_else(|| settings.wanxiang_path.clone())
        .ok_or_else(|| ImeeError::Config(
            "尚未指定万象词库目录。请在设置中选择，或运行 `imee-cli deploy --wanxiang \"C:\\path\\to\\Rime\"`。".into(),
        ))?;
    let source = if source.is_absolute() {
        source
    } else {
        std::env::current_dir().at(".")?.join(source)
    };
    let inspection = inspect_source(&source)?;
    if !inspection.valid {
        return Err(ImeeError::WanxiangInvalid {
            path: source.clone(),
            reason: inspection.errors.join("\n"),
        });
    }
    let source_canonical = crate::config::clean_path(std::fs::canonicalize(&source).at(&source)?);
    // Detection uses the settings as provided; explicit manual engine paths win.
    let runtime = detect_runtime(settings, paths)?;
    let mut mirror = mirror_source(&source_canonical, &paths.workspace, &paths.mirror_manifest)?;
    mirror.source = source_canonical.clone();
    mirror.target = crate::config::clean_path(mirror.target);
    let raw_catalog = build_catalog(&paths.workspace)?;
    let mut enabled = options
        .enabled_schemas
        .clone()
        .or_else(|| settings.enabled_schemas.clone())
        .unwrap_or_else(|| raw_catalog.default_enabled.clone());
    enabled.retain(|id| raw_catalog.find(id).is_some());
    enabled.dedup();
    if enabled.is_empty() {
        return Err(ImeeError::Config(
            "至少需要启用一个有效的 Rime 方案。".into(),
        ));
    }
    // Optional dictionary choices are persisted in Imee settings, never in the
    // read-only Wanxiang source. Apply them to the fresh workspace mirror
    // before librime compiles the dictionaries.
    let _overlaid_dictionaries =
        crate::dictionaries::apply_selected_dictionaries(paths, &paths.workspace, &enabled, settings)?;
    let patch = crate::catalog::write_rime_patch(
        &paths.workspace,
        &enabled,
        settings.general.capslock_switches_ime,
    )?;
    let _ = patch;
    // Keep the real logs. If compilation fails, recent logs are attached to the report.
    let deploy_result = RimeEngine::deploy(&runtime, &paths.workspace, &paths.logs);
    let mut log_files: Vec<String> = recent_logs(&paths.logs, since);
    if let Err(e) = deploy_result {
        let tail = log_tail(&log_files, 16);
        let report = DeployReport {
            success: false,
            timestamp: unix_now(),
            source: source_canonical,
            workspace: paths.workspace.clone(),
            runtime: runtime_summary(&runtime),
            enabled_schemas: enabled,
            mirror,
            catalog: raw_catalog,
            probe: None,
            warnings: inspection.warnings,
            errors: vec![e.to_string(), tail.join("\n")],
            log_files,
            duration_ms: started.elapsed().as_millis(),
        };
        let _ = persist_report(paths, &report);
        return Err(e);
    }

    let catalog = build_catalog(&paths.workspace)?;
    let mut warnings = inspection.warnings;
    warnings.extend(catalog.warnings.iter().cloned());
    if catalog.schemas.iter().all(|s| s.source != "compiled") {
        warnings.push("Rime 没有生成任何已编译方案文件（build/*.schema.yaml）。".into());
    }
    let build = paths.workspace.join("build");
    if !build.join("default.yaml").is_file() {
        warnings.push("未找到 build/default.yaml：Rime 可能没有生成默认配置。".into());
    }
    for id in &enabled {
        if !build.join(format!("{id}.schema.yaml")).is_file() {
            warnings.push(format!(
                "未找到编译后的方案 build/{id}.schema.yaml，该方案可能缺少依赖或部署失败。"
            ));
        }
    }
    let probe = if options.skip_probe {
        None
    } else {
        match probe_engine(&runtime, &paths.workspace, &paths.logs, &catalog, &enabled) {
            Ok(p) => Some(p),
            Err(e) => {
                log_files = recent_logs(&paths.logs, since);
                let tail = log_tail(&log_files, 20);
                let report = DeployReport {
                    success: false,
                    timestamp: unix_now(),
                    source: source_canonical,
                    workspace: paths.workspace.clone(),
                    runtime: runtime_summary(&runtime),
                    enabled_schemas: enabled,
                    mirror,
                    catalog,
                    probe: None,
                    warnings,
                    errors: vec![e.to_string(), tail.join("\n")],
                    log_files,
                    duration_ms: started.elapsed().as_millis(),
                };
                let _ = persist_report(paths, &report);
                return Err(e);
            }
        }
    };
    let report = DeployReport {
        success: true,
        timestamp: unix_now(),
        source: source_canonical.clone(),
        workspace: paths.workspace.clone(),
        runtime: runtime_summary(&runtime),
        enabled_schemas: enabled.clone(),
        mirror,
        catalog: catalog.clone(),
        probe,
        warnings,
        errors: Vec::new(),
        log_files,
        duration_ms: started.elapsed().as_millis(),
    };
    persist_report(paths, &report)?;
    let catalog_json =
        serde_json::to_string_pretty(&catalog).map_err(|e| ImeeError::Other(e.to_string()))?;
    std::fs::write(&paths.catalog, catalog_json).at(&paths.catalog)?;
    if options.persist_settings {
        settings.wanxiang_path = Some(source_canonical);
        settings.enabled_schemas = Some(enabled);
        if settings.engine_path.is_none() && runtime.origin == "manual" {
            settings.engine_path = Some(runtime.dll.clone());
        }
        if settings.shared_data_dir.is_none() && runtime.origin == "manual" {
            settings.shared_data_dir = Some(runtime.shared_data_dir.clone());
        }
        paths.save_settings(settings)?;
    }
    Ok(report)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn persist_report(paths: &AppPaths, report: &DeployReport) -> Result<()> {
    let body = serde_json::to_string_pretty(report).map_err(|e| ImeeError::Other(e.to_string()))?;
    std::fs::write(&paths.deploy_report, body).at(&paths.deploy_report)
}

pub fn load_report(paths: &AppPaths) -> Option<DeployReport> {
    let text = std::fs::read_to_string(&paths.deploy_report).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn load_catalog_cached(paths: &AppPaths) -> Result<Catalog> {
    let text = std::fs::read_to_string(&paths.catalog).map_err(|_| ImeeError::NotDeployed)?;
    serde_json::from_str(&text).map_err(|e| ImeeError::Config(e.to_string()))
}
