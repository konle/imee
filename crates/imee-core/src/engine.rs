//! Safe high-level wrapper around librime. One `RimeEngine` lives in the daemon.

use crate::error::{ImeeError, IoContext, Result};
use crate::protocol::{
    CandidateInfo, CompositionInfo, EngineSnapshot, EngineStatus, KeyOutcome, MenuPage,
};
use crate::rime::{
    Bool, RimeApiRaw, RimeCommit, RimeContext, RimeLibrary, RimeMenu, RimeSchemaList,
    RimeSessionId, RimeStatus, RimeTraits, take_c_string,
};
use crate::runtime::RimeRuntime;
use std::ffi::{CStr, CString, c_char, c_int};
use std::path::Path;
use std::ptr;

/// High-level Rime engine. Not `Sync`: callers serialise access (the daemon uses a mutex).
pub struct RimeEngine {
    lib: RimeLibrary,
    version: String,
}

fn cstring(value: &str) -> Result<CString> {
    CString::new(value).map_err(|_| ImeeError::Rime(format!("字符串包含 NUL：{value:?}")))
}

impl RimeEngine {
    fn raw(&self) -> &RimeApiRaw {
        self.lib.raw()
    }

    /// Load librime and start the service. A pending incremental maintenance pass
    /// (including the first Wanxiang dictionary build) is awaited before returning.
    pub fn start(runtime: &RimeRuntime, workspace: &Path, logs: &Path) -> Result<Self> {
        std::fs::create_dir_all(workspace).at(workspace)?;
        std::fs::create_dir_all(logs).at(logs)?;
        let user = cstring(&workspace.to_string_lossy())?;
        let shared = cstring(&runtime.shared_data_dir.to_string_lossy())?;
        let log = cstring(&logs.to_string_lossy())?;
        let staging = cstring(&workspace.join("build").to_string_lossy())?;
        let lib = RimeLibrary::load(&runtime.dll)?;
        let mut traits = RimeTraits::new(
            &shared,
            &user,
            c"imee",
            c"Imee",
            c"0.1.0",
            c"rime.imee",
            &log,
            &staging,
        );
        unsafe {
            let api = lib.raw();
            let setup = api
                .setup
                .ok_or_else(|| ImeeError::Rime("RimeApi.setup 不存在".into()))?;
            let initialize = api
                .initialize
                .ok_or_else(|| ImeeError::Rime("RimeApi.initialize 不存在".into()))?;
            setup(&mut traits);
            initialize(&mut traits);
            if let Some(start_maintenance) = api.start_maintenance {
                if start_maintenance(0) != 0 {
                    if let Some(join) = api.join_maintenance_thread {
                        join();
                    }
                }
            }
        }
        let version = lib.version();
        Ok(Self { lib, version })
    }

    /// Perform a synchronous full workspace deployment and finalise the deployer.
    /// This reads the Wanxiang mirror (schemas, dictionaries, Lua, grammar model)
    /// using librime itself — Imee never tries to re-implement Rime's YAML engine.
    pub fn deploy(runtime: &RimeRuntime, workspace: &Path, logs: &Path) -> Result<()> {
        std::fs::create_dir_all(workspace).at(workspace)?;
        std::fs::create_dir_all(logs).at(logs)?;
        let user = cstring(&workspace.to_string_lossy())?;
        let shared = cstring(&runtime.shared_data_dir.to_string_lossy())?;
        let log = cstring(&logs.to_string_lossy())?;
        let staging = cstring(&workspace.join("build").to_string_lossy())?;
        let lib = RimeLibrary::load(&runtime.dll)?;
        let mut traits = RimeTraits::new(
            &shared,
            &user,
            c"imee",
            c"Imee",
            c"0.1.0",
            c"rime.imee.deploy",
            &log,
            &staging,
        );
        unsafe {
            let api = lib.raw();
            let setup = api
                .setup
                .ok_or_else(|| ImeeError::Rime("RimeApi.setup 不存在".into()))?;
            let deployer_init = api
                .deployer_initialize
                .ok_or_else(|| ImeeError::Rime("RimeApi.deployer_initialize 不存在".into()))?;
            let deploy = api
                .deploy
                .ok_or_else(|| ImeeError::Rime("RimeApi.deploy 不存在".into()))?;
            setup(&mut traits);
            deployer_init(&mut traits);
            let ok = deploy();
            if let Some(finalize) = api.finalize {
                finalize();
            }
            if ok == 0 {
                return Err(ImeeError::Rime(format!(
                    "Rime 部署返回失败，请检查部署日志：{}",
                    logs.display()
                )));
            }
        }
        Ok(())
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn create_session(&self) -> Result<RimeSessionId> {
        let id = unsafe {
            (self
                .raw()
                .create_session
                .ok_or_else(|| ImeeError::Rime("create_session 缺失".into()))?)()
        };
        if id == 0 {
            return Err(ImeeError::Rime("create_session 返回 0".into()));
        }
        Ok(id)
    }

    pub fn destroy_session(&self, id: RimeSessionId) {
        if let Some(f) = self.raw().destroy_session {
            unsafe { f(id) };
        }
    }

    pub fn find_session(&self, id: RimeSessionId) -> bool {
        self.raw()
            .find_session
            .map(|f| unsafe { f(id) != 0 })
            .unwrap_or(false)
    }

    pub fn drain_commit(&self, id: RimeSessionId) -> Option<String> {
        let get = self.raw().get_commit?;
        let mut commit = RimeCommit {
            data_size: (std::mem::size_of::<RimeCommit>() - std::mem::size_of::<c_int>()) as c_int,
            text: ptr::null_mut(),
        };
        let got = unsafe { get(id, &mut commit) };
        if got == 0 {
            return None;
        }
        let text = unsafe { take_c_string(commit.text) };
        if let Some(free) = self.raw().free_commit {
            unsafe { free(&mut commit) };
        }
        if text.is_empty() { None } else { Some(text) }
    }

    fn get_status(&self, id: RimeSessionId) -> EngineStatus {
        let mut out = EngineStatus::default();
        let Some(get) = self.raw().get_status else {
            return out;
        };
        let mut status: RimeStatus = unsafe { std::mem::zeroed() };
        status.data_size =
            (std::mem::size_of::<RimeStatus>() - std::mem::size_of::<c_int>()) as c_int;
        let ok = unsafe { get(id, &mut status) };
        if ok != 0 {
            out.schema_id = unsafe { take_c_string(status.schema_id) };
            out.schema_name = unsafe { take_c_string(status.schema_name) };
            out.disabled = status.is_disabled != 0;
            out.composing = status.is_composing != 0;
            out.ascii_mode = status.is_ascii_mode != 0;
            out.full_shape = status.is_full_shape != 0;
            out.simplified = status.is_simplified != 0;
            out.traditional = status.is_traditional != 0;
            out.ascii_punct = status.is_ascii_punct != 0;
            if let Some(free) = self.raw().free_status {
                unsafe { free(&mut status) };
            }
        }
        out
    }

    fn get_context(
        &self,
        id: RimeSessionId,
    ) -> (Option<CompositionInfo>, Option<MenuPage>, Option<String>) {
        let Some(get) = self.raw().get_context else {
            return (None, None, None);
        };
        let mut ctx: RimeContext = unsafe { std::mem::zeroed() };
        ctx.data_size =
            (std::mem::size_of::<RimeContext>() - std::mem::size_of::<c_int>()) as c_int;
        if unsafe { get(id, &mut ctx) } == 0 {
            return (None, None, None);
        }
        let comp = if ctx.composition.preedit.is_null() {
            None
        } else {
            let preedit = unsafe { take_c_string(ctx.composition.preedit) };
            if preedit.is_empty() && ctx.composition.length <= 0 {
                None
            } else {
                Some(CompositionInfo {
                    preedit,
                    cursor_pos: ctx.composition.cursor_pos.max(0) as usize,
                    sel_start: ctx.composition.sel_start.max(0) as usize,
                    sel_end: ctx.composition.sel_end.max(0) as usize,
                })
            }
        };
        let preview = if ctx.commit_text_preview.is_null() {
            None
        } else {
            let s = unsafe { take_c_string(ctx.commit_text_preview) };
            if s.is_empty() { None } else { Some(s) }
        };
        let menu = self.read_menu(&ctx.menu, ctx.select_labels);
        if let Some(free) = self.raw().free_context {
            unsafe { free(&mut ctx) };
        }
        (comp, menu, preview)
    }

    fn read_menu(&self, menu: &RimeMenu, labels: *mut *mut c_char) -> Option<MenuPage> {
        if menu.num_candidates <= 0 || menu.candidates.is_null() {
            return None;
        }
        let count = menu.num_candidates as usize;
        let mut candidates = Vec::with_capacity(count);
        let keys = if menu.select_keys.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(menu.select_keys) }
                .to_string_lossy()
                .into_owned()
        };
        for i in 0..count {
            let cand = unsafe { &*menu.candidates.add(i) };
            let mut label = if !labels.is_null() {
                let p = unsafe { *labels.add(i) };
                if p.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
                }
            } else {
                String::new()
            };
            if label.is_empty() {
                label = keys
                    .chars()
                    .nth(i)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| (i + 1).to_string());
            }
            candidates.push(CandidateInfo {
                text: unsafe { take_c_string(cand.text) },
                comment: unsafe { take_c_string(cand.comment) },
                label,
            });
        }
        Some(MenuPage {
            page_size: menu.page_size.max(1) as usize,
            page_no: menu.page_no.max(0) as usize,
            is_last_page: menu.is_last_page != 0,
            highlighted: menu.highlighted_candidate_index.max(0) as usize,
            candidates,
        })
    }

    pub fn snapshot(&self, id: RimeSessionId) -> EngineSnapshot {
        self.snapshot_with_switches(id, &[])
    }

    /// Snapshot including live switch states for the given schema definition.
    pub fn snapshot_with_switches(
        &self,
        id: RimeSessionId,
        switches: &[crate::catalog::SwitchInfo],
    ) -> EngineSnapshot {
        let status = self.get_status(id);
        let (composition, menu, commit_preview) = self.get_context(id);
        let input = self
            .raw()
            .get_input
            .map(|f| {
                let p = unsafe { f(id) };
                if p.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
                }
            })
            .unwrap_or_default();
        let options = self.query_options(id, switches);
        EngineSnapshot {
            status,
            composition,
            menu,
            commit_preview,
            input,
            options,
            engine_ready: true,
            notice: String::new(),
        }
    }

    /// Produce the state list for the currently active schema's switches using
    /// librime itself. This is what makes the menu reflect live YAML configuration.
    fn query_options(
        &self,
        id: RimeSessionId,
        switches: &[crate::catalog::SwitchInfo],
    ) -> Vec<crate::protocol::OptionState> {
        use crate::protocol::OptionState;
        let mut out = Vec::new();
        for sw in switches {
            let mut active = 0usize;
            let labels = sw.labels();
            let mut option_names = Vec::new();
            let mut values = Vec::new();
            if !sw.options.is_empty() {
                option_names = sw.options.clone();
                for name in &option_names {
                    let on = self.get_option_bool(id, name);
                    values.push(on);
                }
                active = values.iter().position(|v| *v).unwrap_or(0);
            } else if let Some(name) = &sw.name {
                option_names.push(name.clone());
                active = usize::from(self.get_option_bool(id, name));
                values.push(active != 0);
                if active >= labels.len() && !labels.is_empty() {
                    active = labels.len() - 1;
                }
            }
            let active_label = labels.get(active).cloned().unwrap_or_default();
            out.push(OptionState {
                name: sw.name.clone(),
                options: option_names,
                labels,
                active,
                active_label,
                values,
                shortcut: None,
            });
        }
        out
    }

    pub fn get_option_bool(&self, id: RimeSessionId, name: &str) -> bool {
        let Ok(c) = cstring(name) else { return false };
        self.raw()
            .get_option
            .map(|f| unsafe { f(id, c.as_ptr()) != 0 })
            .unwrap_or(false)
    }

    pub fn set_option(&self, id: RimeSessionId, name: &str, value: bool) -> Result<()> {
        let c = cstring(name)?;
        let f = self
            .raw()
            .set_option
            .ok_or_else(|| ImeeError::Rime("set_option 缺失".into()))?;
        unsafe { f(id, c.as_ptr(), value as Bool) };
        Ok(())
    }

    pub fn process_key(&self, id: RimeSessionId, keycode: i32, mask: u32) -> KeyOutcome {
        self.process_key_with_switches(id, keycode, mask, &[])
    }

    pub fn process_key_with_switches(
        &self,
        id: RimeSessionId,
        keycode: i32,
        mask: u32,
        switches: &[crate::catalog::SwitchInfo],
    ) -> KeyOutcome {
        let consumed = self
            .raw()
            .process_key
            .map(|f| {
                // The public C API uses librime's native modifier layout: the
                // low byte matches X11/ibus masks, while flags above bit 7
                // (CapsLock handled by Rime, and especially Release) live in
                // the high 16 bits. TSF clients send Weasel-compatible ibus
                // masks, so expand them exactly like Weasel's server does.
                let native_mask = (mask & 0xff) | ((mask & 0xff00) << 16);
                unsafe { f(id, keycode, native_mask as c_int) != 0 }
            })
            .unwrap_or(false);
        let commit = self.drain_commit(id);
        let snapshot = self.snapshot_with_switches(id, switches);
        KeyOutcome {
            consumed,
            commit,
            snapshot,
        }
    }

    pub fn select_candidate_on_page(
        &self,
        id: RimeSessionId,
        index: usize,
        switches: &[crate::catalog::SwitchInfo],
    ) -> Result<KeyOutcome> {
        let f = self
            .raw()
            .select_candidate_on_current_page
            .ok_or_else(|| ImeeError::Rime("select_candidate_on_current_page 缺失".into()))?;
        let selected = unsafe { f(id, index) != 0 };
        if !selected {
            return Err(ImeeError::Rime(format!(
                "无法选择当前页第 {} 个候选",
                index + 1
            )));
        }
        let commit = self.drain_commit(id);
        Ok(KeyOutcome {
            consumed: true,
            commit,
            snapshot: self.snapshot_with_switches(id, switches),
        })
    }

    pub fn clear_composition(&self, id: RimeSessionId) {
        if let Some(f) = self.raw().clear_composition {
            unsafe { f(id) };
        }
    }

    pub fn select_schema(&self, id: RimeSessionId, schema_id: &str) -> Result<()> {
        let c = cstring(schema_id)?;
        let f = self
            .raw()
            .select_schema
            .ok_or_else(|| ImeeError::Rime("select_schema 缺失".into()))?;
        if unsafe { f(id, c.as_ptr()) } == 0 {
            return Err(ImeeError::Rime(format!("无法切换到方案 {schema_id}")));
        }
        Ok(())
    }

    pub fn schema_list(&self) -> Vec<(String, String)> {
        let Some(get) = self.raw().get_schema_list else {
            return Vec::new();
        };
        let mut list = RimeSchemaList {
            size: 0,
            list: ptr::null_mut(),
        };
        if unsafe { get(&mut list) } == 0 || list.list.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for i in 0..list.size {
            let item = unsafe { &*list.list.add(i) };
            let id = unsafe { take_c_string(item.schema_id) };
            let name_ptr = item.name;
            // `name` is documented as char* but not always owned by the list; copy and let free_schema_list handle it.
            let name = unsafe { take_c_string(name_ptr) };
            out.push((id, name));
        }
        if let Some(free) = self.raw().free_schema_list {
            unsafe { free(&mut list) };
        }
        out
    }

    /// Raw label helper used by diagnostics: asks librime for generated state labels.
    pub fn state_label(&self, id: RimeSessionId, option: &str, state: bool) -> Option<String> {
        let name = CString::new(option).ok()?;
        let get = self.raw().get_state_label?;
        let p = unsafe { get(id, name.as_ptr(), state as Bool) };
        if p.is_null() {
            None
        } else {
            Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
        }
    }
}

impl Drop for RimeEngine {
    fn drop(&mut self) {
        if let Some(finalize) = self.raw().finalize {
            unsafe { finalize() };
        }
    }
}
