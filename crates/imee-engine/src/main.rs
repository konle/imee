//! Imee engine daemon. Hosts exactly one librime instance (with all Wanxiang Lua
//! and grammar state) and serves any number of TSF client threads over a local
//! named pipe. All menus are generated from the compiled YAML catalog.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use imee_core::VERSION;
use imee_core::catalog::{Catalog, SwitchInfo};
use imee_core::config::AppPaths;
use imee_core::deploy::load_catalog_cached;
use imee_core::engine::RimeEngine;
use imee_core::error::{ImeeError, Result};
use imee_core::ipc::{PipeEndpoint, PipeListener};
use imee_core::options::OptionStore;
use imee_core::protocol::{
    EngineSnapshot, MenuAction, MenuModel, OptionState, Request, Response, SchemaMenuEntry,
};
use imee_core::runtime::detect_runtime;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct EngineState {
    engine: Mutex<RimeEngine>,
    /// User-fixed switch values. Protected independently of the Rime engine so
    /// it can be inspected even while an action is being persisted.
    options: Mutex<OptionStore>,
    catalog: Catalog,
    enabled: Vec<String>,
    hotkey: String,
    caption: String,
}

struct Shared {
    paths: AppPaths,
    state: EngineState,
    /// Live Rime session ids, including TSF hosts, tray and settings previews.
    /// The engine is the authority for publishing a switch change to all of them.
    sessions: Mutex<Vec<usize>>,
    stop: AtomicBool,
    started: std::time::Instant,
}

fn log(paths: &AppPaths, message: &str) {
    let _ = std::fs::create_dir_all(&paths.logs);
    let line = format!("[{}] {}\n", iso_now(), message);
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.logs.join("engine.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

fn iso_now() -> String {
    // A compact local timestamp is sufficient for diagnostics; avoids a chrono dependency.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

struct SessionGuard {
    shared: Arc<Shared>,
    id: usize,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        let engine = self.shared.state.engine.lock().unwrap();
        engine.destroy_session(self.id);
        if let Ok(mut sessions) = self.shared.sessions.lock() {
            sessions.retain(|id| *id != self.id);
        }
        log(
            &self.shared.paths,
            &format!("session {:#x} closed", self.id),
        );
    }
}

fn state_response(shared: &Shared, engine: &RimeEngine, session: usize) -> EngineSnapshot {
    let initial = engine.snapshot(session);
    let switches = shared.state.catalog.switches(&initial.status.schema_id);
    engine.snapshot_with_switches(session, switches)
}

fn apply_switch(
    engine: &RimeEngine,
    session: usize,
    switches: &[SwitchInfo],
    index: usize,
    target: Option<usize>,
) -> Result<usize> {
    let sw = switches
        .get(index)
        .ok_or_else(|| ImeeError::Other("菜单中不存在该开关".into()))?;
    let count = sw.labels().len().max(1);
    if sw.options.is_empty() {
        let name = sw
            .name
            .as_ref()
            .ok_or_else(|| ImeeError::Other("开关缺少名称".into()))?;
        let labels = sw.labels();
        let current =
            usize::from(engine.get_option_bool(session, name)).min(labels.len().saturating_sub(1));
        let next = target.unwrap_or(current + 1) % count;
        engine.set_option(session, name, next != 0)?;
        Ok(next)
    } else {
        let next = target.unwrap_or(0) % count;
        for (i, option) in sw.options.iter().enumerate() {
            engine.set_option(session, option, i == next)?;
        }
        Ok(next)
    }
}

/// Persist one canonical switch value. A write failure is logged but never
/// breaks typing; the live Rime state has already changed at this point.
fn remember_switch(shared: &Shared, schema: &str, switch_id: &str, state: usize) {
    let mut store = shared
        .state
        .options
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !store.set(schema, switch_id, state) {
        return;
    }
    match store.save(&shared.paths.options) {
        Ok(()) => log(
            &shared.paths,
            &format!("remember {schema} / {switch_id} = {state}"),
        ),
        Err(e) => log(&shared.paths, &format!("remember failed: {e}")),
    }
}

/// Compare the option vectors of one Rime operation. Only a difference caused
/// by that operation is written, so Rime's automatic `reset:` values never
/// overwrite an explicit choice made earlier by the user.
fn remember_changes(
    shared: &Shared,
    schema: &str,
    before: &[OptionState],
    after: &[OptionState],
) -> bool {
    let mut changed = false;
    for a in after {
        if let Some(b) = before.iter().find(|b| b.id() == a.id()) {
            if b.active != a.active {
                remember_switch(shared, schema, &a.id(), a.active);
                changed = true;
            }
        }
    }
    changed
}

/// Push saved options to every other live session of the same schema. This
/// makes a tray/settings/context-menu change visible immediately in the TSF
/// session being used for typing, without waiting for deactivation.
fn publish_options(shared: &Shared, engine: &RimeEngine, origin: usize, schema: &str) {
    let ids: Vec<usize> = shared
        .sessions
        .lock()
        .map(|s| s.iter().copied().filter(|id| *id != origin).collect())
        .unwrap_or_default();
    for id in ids {
        if !engine.find_session(id) {
            continue;
        }
        if engine.snapshot(id).status.schema_id != schema {
            continue;
        }
        if let Err(e) = restore_fixed_options(shared, engine, id) {
            log(
                &shared.paths,
                &format!("publish {schema} to session {id:#x} failed: {e}"),
            );
        }
    }
}

/// Reapply fixed options to a freshly created or re-selected Rime session.
/// Wanxiang/Rime `reset:` is deliberately overridden after session startup.
fn restore_fixed_options(
    shared: &Shared,
    engine: &RimeEngine,
    session: usize,
) -> Result<EngineSnapshot> {
    let initial = engine.snapshot(session);
    let schema = initial.status.schema_id;
    let switches = shared.state.catalog.switches(&schema);
    let mut snapshot = engine.snapshot_with_switches(session, switches);
    let saved = shared
        .state
        .options
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .schemas
        .get(&schema)
        .cloned()
        .unwrap_or_default();
    if saved.is_empty() {
        return Ok(snapshot);
    }
    let mut applied = 0usize;
    for (index, sw) in switches.iter().enumerate() {
        if let Some(state) = saved.get(&sw.id()).copied() {
            let count = sw.labels().len().max(1);
            apply_switch(engine, session, switches, index, Some(state % count))?;
            applied += 1;
        }
    }
    snapshot = engine.snapshot_with_switches(session, switches);
    if applied > 0 {
        log(
            &shared.paths,
            &format!("restored {applied} saved switch value(s) for {schema}"),
        );
    }
    Ok(snapshot)
}

fn build_menu(shared: &Shared, engine: &RimeEngine, session: usize) -> MenuModel {
    let initial = engine.snapshot(session);
    let switches = shared.state.catalog.switches(&initial.status.schema_id);
    let mut snapshot = engine.snapshot_with_switches(session, switches);
    let active_schema = if snapshot.status.schema_id.is_empty() {
        initial.status.schema_id.clone()
    } else {
        snapshot.status.schema_id.clone()
    };
    if let Some(info) = shared.state.catalog.find(&active_schema) {
        for sw in &mut snapshot.options {
            sw.shortcut = info.shortcuts.get(&sw.id()).cloned();
        }
    }
    let mut schemas = Vec::new();
    for id in &shared.state.enabled {
        if let Some(info) = shared.state.catalog.find(id) {
            schemas.push(SchemaMenuEntry {
                id: info.id.clone(),
                name: info.name.clone(),
                description: info.summary(),
                role: info.role.clone(),
                active: info.id == active_schema,
            });
        }
    }
    let title = if shared.state.caption.is_empty() {
        "Imee 菜单".to_string()
    } else {
        shared.state.caption.clone()
    };
    MenuModel {
        title,
        caption: shared.state.caption.clone(),
        engine_ready: true,
        schema_id: active_schema,
        schema_name: snapshot.status.schema_name.clone(),
        schemas,
        switches: snapshot.options,
        hotkey: shared
            .paths
            .load_settings()
            .map(|settings| settings.menu_hotkey)
            .unwrap_or_else(|_| shared.state.hotkey.clone()),
        notice: String::new(),
    }
}

fn handle_connection(shared: &Arc<Shared>, mut endpoint: PipeEndpoint) {
    let mut session: Option<SessionGuard> = None;
    loop {
        let request: Request = match endpoint.recv() {
            Ok(r) => r,
            Err(_) => break,
        };
        let is_shutdown = matches!(request, Request::Shutdown);
        let response = dispatch(shared, &mut session, request);
        let send_result = endpoint.send(&response);
        if is_shutdown {
            break;
        }
        if send_result.is_err() {
            break;
        }
    }
    drop(session.take());
}

fn dispatch(
    shared: &Arc<Shared>,
    session: &mut Option<SessionGuard>,
    request: Request,
) -> Response {
    let result: Result<Response> = (|| match request {
        Request::Ping | Request::Info => Ok(Response::Pong {
            pid: std::process::id(),
            version: VERSION.into(),
            engine_ready: true,
            notice: String::new(),
            home: shared.paths.home.to_string_lossy().into_owned(),
        }),
        Request::Shutdown => {
            shared.stop.store(true, Ordering::SeqCst);
            let name = shared.paths.pipe_name();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(40));
                if let Ok(mut wake) =
                    imee_core::ipc::connect_pipe(&name, Duration::from_millis(300))
                {
                    let _ = wake.send(&Request::Ping);
                    let _: std::result::Result<Response, _> = wake.recv();
                }
            });
            Ok(Response::Ok)
        }
        Request::CreateSession => {
            if let Some(existing) = session.as_ref() {
                return Ok(Response::Session {
                    session: existing.id as u64,
                });
            }
            let id = {
                let engine = shared.state.engine.lock().unwrap();
                let id = engine.create_session()?;
                if let Err(e) = restore_fixed_options(shared, &engine, id) {
                    engine.destroy_session(id);
                    return Err(e);
                }
                id
            };
            *session = Some(SessionGuard {
                shared: Arc::clone(shared),
                id,
            });
            if let Ok(mut sessions) = shared.sessions.lock() {
                sessions.push(id);
            }
            log(
                &shared.paths,
                &format!("session {id:#x} created ({})", shared.paths.home.display()),
            );
            Ok(Response::Session { session: id as u64 })
        }
        Request::ProcessKey { keycode, mask } => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            let initial = engine.snapshot(sid);
            let schema = initial.status.schema_id;
            let switches = shared.state.catalog.switches(&schema);
            let before = engine.snapshot_with_switches(sid, switches);
            let mut outcome = engine.process_key_with_switches(sid, keycode, mask, switches);
            if outcome.snapshot.status.schema_id == schema {
                if remember_changes(shared, &schema, &before.options, &outcome.snapshot.options) {
                    publish_options(shared, &engine, sid, &schema);
                }
            } else {
                // Shift+Space/select next can switch schema inside Rime. Apply
                // that schema's fixed choices instead of leaking flags over.
                outcome.snapshot = restore_fixed_options(shared, &engine, sid)?;
            }
            Ok(Response::Key(outcome))
        }
        Request::SelectCandidate { on_page } => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            let initial = engine.snapshot(sid);
            let switches = shared.state.catalog.switches(&initial.status.schema_id);
            let before = engine.snapshot_with_switches(sid, switches);
            let outcome = engine.select_candidate_on_page(sid, on_page, switches)?;
            let changed = remember_changes(
                shared,
                &initial.status.schema_id,
                &before.options,
                &outcome.snapshot.options,
            );
            if changed {
                publish_options(shared, &engine, sid, &initial.status.schema_id);
            }
            Ok(Response::Key(outcome))
        }
        Request::CancelComposition => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            engine.clear_composition(sid);
            Ok(Response::State(state_response(shared, &engine, sid)))
        }
        Request::GetState => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            Ok(Response::State(state_response(shared, &engine, sid)))
        }
        Request::GetMenu => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            Ok(Response::Menu(build_menu(shared, &engine, sid)))
        }
        Request::MenuAction { action } => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            let before = engine.snapshot(sid);
            let switches = shared
                .state
                .catalog
                .switches(&before.status.schema_id)
                .to_vec();
            let before = engine.snapshot_with_switches(sid, &switches);
            let schema = before.status.schema_id.clone();
            let mut switches_changed = false;
            match action {
                MenuAction::SelectSchema { id } => {
                    if shared.state.catalog.find(&id).is_none() {
                        return Err(ImeeError::Other(format!("未知方案：{id}")));
                    }
                    engine.clear_composition(sid);
                    engine.select_schema(sid, &id)?;
                    let _ = restore_fixed_options(shared, &engine, sid)?;
                    log(&shared.paths, &format!("switch schema → {id}"));
                }
                MenuAction::CycleSwitch { index } => {
                    let sw = switches
                        .get(index)
                        .ok_or_else(|| ImeeError::Other("菜单中不存在该开关".into()))?;
                    let active = if sw.options.is_empty() {
                        let name = sw.name.as_deref().unwrap_or("");
                        usize::from(engine.get_option_bool(sid, name))
                    } else {
                        sw.options
                            .iter()
                            .position(|o| engine.get_option_bool(sid, o))
                            .unwrap_or(0)
                    };
                    let count = sw.labels().len().max(1);
                    let next = apply_switch(&engine, sid, &switches, index, Some(active + 1))?;
                    remember_switch(shared, &schema, &sw.id(), next);
                    switches_changed = true;
                    log(
                        &shared.paths,
                        &format!(
                            "cycle switch {} → {} (was {}, {} states)",
                            sw.id(),
                            next,
                            active,
                            count
                        ),
                    );
                }
                MenuAction::SetSwitch { index, state } => {
                    let applied = apply_switch(&engine, sid, &switches, index, Some(state))?;
                    remember_switch(shared, &schema, &switches[index].id(), applied);
                    switches_changed = true;
                    log(
                        &shared.paths,
                        &format!("set switch {} = {}", switches[index].id(), applied),
                    );
                }
            }
            if switches_changed {
                publish_options(shared, &engine, sid, &schema);
            }
            Ok(Response::Menu(build_menu(shared, &engine, sid)))
        }
        Request::SetOption { name, value } => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            let initial = engine.snapshot(sid);
            let switches = shared.state.catalog.switches(&initial.status.schema_id);
            let before = engine.snapshot_with_switches(sid, switches);
            engine.set_option(sid, &name, value)?;
            let state = state_response(shared, &engine, sid);
            let changed = remember_changes(
                shared,
                &initial.status.schema_id,
                &before.options,
                &state.options,
            );
            if changed {
                publish_options(shared, &engine, sid, &initial.status.schema_id);
            }
            Ok(Response::State(state))
        }
        Request::SelectSchema { id } => {
            let sid = require_session(session)?;
            let engine = shared.state.engine.lock().unwrap();
            engine.select_schema(sid, &id)?;
            let state = restore_fixed_options(shared, &engine, sid)?;
            log(&shared.paths, &format!("request switch schema → {id}"));
            Ok(Response::State(state))
        }
    })();
    match result {
        Ok(resp) => resp,
        Err(e) => {
            log(&shared.paths, &format!("request error: {e}"));
            Response::Error {
                message: e.to_string(),
            }
        }
    }
}

fn require_session(session: &mut Option<SessionGuard>) -> Result<usize> {
    session
        .as_ref()
        .map(|s| s.id)
        .ok_or_else(|| ImeeError::Ipc("尚未创建 Rime 会话".into()))
}

fn read_caption(workspace: &std::path::Path) -> String {
    for rel in ["build/default.yaml", "default.yaml"] {
        let path = workspace.join(rel);
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(value) = serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text) {
                if let Some(caption) = value
                    .get("switcher")
                    .and_then(|v| v.get("caption"))
                    .and_then(|v| v.as_str())
                {
                    if !caption.trim().is_empty() {
                        return caption.trim().to_string();
                    }
                }
            }
        }
        if rel.starts_with("build/") {
            continue;
        }
    }
    "Imee 菜单".into()
}

fn parse_home() -> AppPaths {
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--home" {
            if let Some(path) = args.next() {
                return AppPaths::new(PathBuf::from(path));
            }
        }
    }
    AppPaths::discover()
}

struct PidGuard {
    path: PathBuf,
    pid: u32,
}

impl Drop for PidGuard {
    fn drop(&mut self) {
        if let Ok(text) = std::fs::read_to_string(&self.path) {
            if text.trim() == self.pid.to_string() {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

fn run() -> Result<()> {
    let paths = parse_home();
    // Login may start this daemon through Run while the tray/TSF notices the
    // pipe is not ready and tries to spawn another. Own the per-home mutex
    // before touching librime so only one process can open its LevelDB stores.
    let _instance = match imee_core::instance::acquire_instance("Engine", &paths.home)
        .map_err(|e| ImeeError::Other(format!("无法创建引擎单实例锁：{e}")))?
    {
        Some(guard) => guard,
        None => return Ok(()),
    };
    paths.ensure_dirs()?;
    if imee_core::instance::deployment_in_progress(&paths.home)
        .map_err(|e| ImeeError::Other(format!("无法检查部署锁：{e}")))?
    {
        log(&paths, "deployment in progress; deferring engine startup");
        return Ok(());
    }
    let pid = std::process::id();
    std::fs::write(&paths.pid_file, pid.to_string())
        .map_err(|e| ImeeError::Other(e.to_string()))?;
    let _pid_guard = PidGuard {
        path: paths.pid_file.clone(),
        pid,
    };
    let settings = paths.load_settings()?;
    let catalog = load_catalog_cached(&paths)?;
    let options = match OptionStore::load(&paths.options) {
        Ok(store) => store,
        Err(e) => {
            log(&paths, &format!("option memory ignored: {e}"));
            OptionStore::default()
        }
    };
    let runtime = detect_runtime(&settings, &paths)?;
    log(
        &paths,
        &format!(
            "starting imee-engine {VERSION} pid={pid} home={}",
            paths.home.display()
        ),
    );
    log(
        &paths,
        &format!(
            "runtime: {} + {}",
            runtime.dll.display(),
            runtime.shared_data_dir.display()
        ),
    );
    let engine = RimeEngine::start(&runtime, &paths.workspace, &paths.logs)?;
    log(
        &paths,
        &format!(
            "librime {} started; {} schemas in catalog",
            engine.version(),
            catalog.schemas.len()
        ),
    );
    let mut enabled = settings
        .enabled_schemas
        .clone()
        .unwrap_or_else(|| catalog.default_enabled.clone());
    enabled.retain(|id| catalog.find(id).is_some());
    let caption = read_caption(&paths.workspace);
    let shared = Arc::new(Shared {
        paths: paths.clone(),
        state: EngineState {
            engine: Mutex::new(engine),
            options: Mutex::new(options),
            catalog,
            enabled,
            hotkey: settings.menu_hotkey.clone(),
            caption,
        },
        sessions: Mutex::new(Vec::new()),
        stop: AtomicBool::new(false),
        started: std::time::Instant::now(),
    });
    let pipe_name = paths.pipe_name();
    let mut listener = PipeListener::bind(&pipe_name)
        .map_err(|e| ImeeError::Ipc(format!("无法监听 {pipe_name}: {e}")))?;
    log(&paths, &format!("listening on {pipe_name}"));
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok(endpoint) => {
                if shared.stop.load(Ordering::SeqCst) {
                    break;
                }
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        handle_connection(&shared, endpoint);
                    }));
                    if result.is_err() {
                        log(
                            &shared.paths,
                            "connection handler panicked; daemon remains alive",
                        );
                    }
                });
            }
            Err(e) => {
                log(&paths, &format!("accept error: {e}"));
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    log(
        &paths,
        &format!("stopping after {:?}", shared.started.elapsed()),
    );
    // Give in-flight responses a moment to leave before Rime finalizes.
    std::thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        let paths = parse_home();
        log(&paths, &format!("fatal: {e}"));
        eprintln!("imee-engine: {e}");
        std::process::exit(2);
    }
}
