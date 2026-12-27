//! TSF text service: thin in-process adapter for key routing, caret
//! observation, commit edit sessions and forwarding renderer commands.

use crate::keys::{self, ALT_MASK, CONTROL_MASK, SHIFT_MASK};
use crate::langbar::LangBarBinding;
use imee_core::appearance::APPEARANCE_OWNER_RENDERER;
use imee_core::brand_icon::BrandMode;
use imee_core::client::{restart_daemon_with, spawn_daemon};
use imee_core::config::{AppPaths, Settings};
use imee_core::context_menu::ContextAction;
use imee_core::ipc::{PipeEndpoint, connect_pipe};
use imee_core::menu_hotkey::{MenuHotkey, parse_menu_hotkey};
use imee_core::protocol::{EngineSnapshot, KeyOutcome, MenuAction, MenuModel, Request, Response};
use imee_core::render_protocol::{
    CaretEvidence, HostCommand, HostEvent, MenuHitMsg, PresenterPointerButton, RENDER_PROTOCOL,
    RenderState, UiRect,
};
use std::cell::{Cell, RefCell};
use std::ffi::{OsString, c_void};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::ptr;
use std::rc::{Rc, Weak};
use std::sync::{Once, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{BOOL, HMODULE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_KEYBOARD_DISABLED, GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION,
    GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, INSERT_TEXT_AT_SELECTION_FLAGS, ITfContext,
    ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl, ITfInsertAtSelection, ITfKeyEventSink,
    ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfRange, ITfSource, ITfTextInputProcessor_Impl,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfThreadMgr, ITfThreadMgrEventSink,
    ITfThreadMgrEventSink_Impl, TF_ANCHOR_END, TF_ANCHOR_START, TF_CONVERSIONMODE_ALPHANUMERIC,
    TF_CONVERSIONMODE_FULLSHAPE, TF_CONVERSIONMODE_NATIVE, TF_DEFAULT_SELECTION,
    TF_ES_ASYNCDONTCARE, TF_ES_READ, TF_ES_READWRITE, TF_SELECTION, TF_TMF_IMMERSIVEMODE,
};
use windows::core::{
    GUID, HRESULT, IUnknown, Interface, PCWSTR, Result as WinResult, VARIANT, implement,
};

pub(crate) fn log_line(paths: &AppPaths, message: &str) {
    let _ = std::fs::create_dir_all(&paths.logs);
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.logs.join("tsf.log"))
    {
        let _ = writeln!(f, "[tsf:{secs}] {message}");
    }
}

fn rect_to_ui_rect(rect: RECT) -> UiRect {
    UiRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn ui_rect_to_rect(rect: UiRect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

/// A TSF caret extent may legitimately have zero width (a thin insertion
/// point) but must have positive height and sane bounds.
fn usable_raw_caret(rect: &RECT) -> bool {
    rect.right >= rect.left
        && rect.bottom > rect.top
        && rect.left > -32_768
        && rect.top > -32_768
        && rect.right < 65_536
        && rect.bottom < 65_536
        && rect.right - rect.left <= 16_384
        && rect.bottom - rect.top <= 16_384
}

struct RimeClient {
    endpoint: PipeEndpoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuHit {
    Schema { index: usize },
    SwitchRow { index: usize },
    ActiveSwitch { index: usize },
    SetSwitch { index: usize, state: usize },
}

impl RimeClient {
    fn connect(paths: &AppPaths) -> std::result::Result<Self, String> {
        let mut endpoint =
            connect_pipe(&paths.pipe_name(), Duration::ZERO).map_err(|e| e.to_string())?;
        let response: Response = endpoint
            .request(&Request::CreateSession)
            .map_err(|e| e.to_string())?;
        match response {
            Response::Session { .. } => Ok(Self { endpoint }),
            Response::Error { message } => Err(message),
            _ => Err("unexpected CreateSession response".into()),
        }
    }

    fn call(&mut self, request: &Request) -> std::result::Result<Response, String> {
        let response: Response = self.endpoint.request(request).map_err(|e| e.to_string())?;
        match response {
            Response::Error { message } => Err(message),
            other => Ok(other),
        }
    }
}

/// Shared state owned by the text service instance and its COM sinks.
pub struct Inner {
    pub paths: AppPaths,
    pub settings: Settings,
    pub(crate) weak_self: Weak<RefCell<Inner>>,
    client: Option<RimeClient>,
    spawn_attempted: bool,
    pub thread_mgr: Option<ITfThreadMgr>,
    pub client_id: u32,
    pub context: Option<ITfContext>,
    event_cookie: u32,
    pub snapshot: EngineSnapshot,
    pub menu: Option<MenuModel>,
    pub menu_selected: usize,
    /// Disposable out-of-process renderer. Its exe can be replaced while this
    /// stable shim remains loaded in Explorer/QQ/terminals.
    host: Option<crate::render_client::UiHost>,
    host_retry_at: Option<Instant>,
    host_failures: u32,
    /// Standard TSF UI element for hosts that render candidates in their own
    /// composition band. Ordinary desktop hosts keep using the external
    /// renderer; see `native_ui` for the TSF contract that decides this.
    native_ui: Option<crate::native_ui::NativeUi>,
    /// Minimal host-owned popup used only when the TSF host is immersive or
    /// AppContainer-restricted and still asks the TIP to draw its own UI.
    presenter: crate::presenter::Presenter,
    host_owned_ui: bool,
    /// Native Windows input-indicator/language-bar item, owned for this TIP
    /// activation only. Shell callbacks read shared state without re-entering.
    langbar: Option<LangBarBinding>,
    /// TrackPopupMenuEx runs a nested Win32 message loop; don't route those
    /// keyboard events through Rime while our native context menu is open.
    context_active: bool,
    pending_down: bool,
    pending_up: bool,
    /// Only retained to synthesize the frozen v0.8 wire field for old helpers.
    /// New renderers ignore it and own validation/cache/fallback themselves.
    last_caret: Option<RECT>,
    caret_context: u64,
    /// Asynchronous TSF extent probe state. Some hosts refuse synchronous
    /// edit sessions but implement the standard async read path used by
    /// Weasel and other TIPs. The result is delivered as a loopback event on
    /// the TSF UI thread; callbacks never borrow `Inner` directly.
    caret_probe_seq: u64,
    caret_probe_pending: Option<u64>,
    caret_probe_not_before: Option<Instant>,
    async_caret: Option<(UiRect, Instant)>,
    commit_sink: Option<crate::commit_sink::CommitSinkWindow>,
    active: bool,
}

impl Inner {
    pub fn new() -> Rc<RefCell<Self>> {
        let paths = AppPaths::discover();
        static PANIC_HOOK: Once = Once::new();
        let hook_paths = paths.clone();
        PANIC_HOOK.call_once(move || {
            std::panic::set_hook(Box::new(move |info| {
                log_line(&hook_paths, &format!("RUST PANIC: {info}"));
            }));
        });
        let settings = paths.load_settings().unwrap_or_default();
        Rc::new_cyclic(|weak: &Weak<RefCell<Inner>>| {
            RefCell::new(Self {
                paths,
                settings,
                weak_self: weak.clone(),
                client: None,
                spawn_attempted: false,
                thread_mgr: None,
                client_id: 0,
                context: None,
                event_cookie: 0,
                snapshot: EngineSnapshot::unavailable("Rime 引擎正在连接…"),
                menu: None,
                menu_selected: 0,
                host: None,
                host_retry_at: None,
                host_failures: 0,
                native_ui: None,
                presenter: crate::presenter::Presenter::new(),
                host_owned_ui: false,
                langbar: None,
                context_active: false,
                pending_down: false,
                pending_up: false,
                last_caret: None,
                caret_context: 1,
                caret_probe_seq: 0,
                caret_probe_pending: None,
                caret_probe_not_before: None,
                async_caret: None,
                commit_sink: None,
                active: false,
            })
        })
    }

    fn spawn_engine(&self) -> Option<PathBuf> {
        let exe = locate_engine_exe()?;
        match spawn_daemon(&self.paths, &exe) {
            Ok(()) => {
                log_line(
                    &self.paths,
                    &format!("spawned engine daemon {}", exe.display()),
                );
                Some(exe)
            }
            Err(e) => {
                log_line(&self.paths, &format!("spawn engine failed: {e}"));
                None
            }
        }
    }

    fn ensure_client(&mut self) -> bool {
        if self.client.is_some() {
            return true;
        }
        match RimeClient::connect(&self.paths) {
            Ok(client) => {
                self.client = Some(client);
                self.spawn_attempted = false;
                true
            }
            Err(e) => {
                if !self.spawn_attempted {
                    self.spawn_attempted = true;
                    self.spawn_engine();
                }
                let _ = e;
                false
            }
        }
    }

    fn rpc(&mut self, request: &Request) -> Option<Response> {
        if !self.ensure_client() {
            self.snapshot =
                EngineSnapshot::unavailable("Rime 引擎未运行。请打开 Imee 设置完成部署。");
            self.refresh_indicator();
            return None;
        }
        let result = self.client.as_mut().map(|c| c.call(request));
        match result {
            Some(Ok(response)) => Some(response),
            Some(Err(e)) => {
                log_line(&self.paths, &format!("rpc error: {e}"));
                self.client = None;
                self.spawn_attempted = false;
                None
            }
            None => None,
        }
    }

    fn refresh_settings(&mut self) {
        if let Ok(settings) = self.paths.load_settings() {
            self.settings = settings;
        }
    }

    /// Publish the engine's real mode to Windows input-mode compartments and
    /// the native indicator item. Called only after `snapshot` changes.
    fn refresh_indicator(&mut self) {
        let ready = self.snapshot.engine_ready;
        let status = &self.snapshot.status;
        let ascii = status.ascii_mode;
        let disabled = !ready || status.disabled;
        if let Some(tm) = self.thread_mgr.clone() {
            let tid = self.client_id;
            if let Ok(global) = unsafe { tm.GetGlobalCompartment() } {
                let open: VARIANT = VARIANT::from(if disabled { 0i32 } else { 1i32 });
                if let Ok(compartment) =
                    unsafe { global.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) }
                {
                    let _ = unsafe { compartment.SetValue(tid, &open) };
                }
                let closed: VARIANT = VARIANT::from(if disabled { 1i32 } else { 0i32 });
                if let Ok(compartment) =
                    unsafe { global.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_DISABLED) }
                {
                    let _ = unsafe { compartment.SetValue(tid, &closed) };
                }
                let mut conversion = if ascii {
                    TF_CONVERSIONMODE_ALPHANUMERIC
                } else {
                    TF_CONVERSIONMODE_NATIVE
                };
                if status.full_shape {
                    conversion |= TF_CONVERSIONMODE_FULLSHAPE;
                }
                let value: VARIANT = VARIANT::from(conversion as i32);
                if let Ok(compartment) = unsafe {
                    global.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION)
                } {
                    let _ = unsafe { compartment.SetValue(tid, &value) };
                }
            }
        }
        if let Some(binding) = &self.langbar {
            let mode = BrandMode::from_engine(ready, ascii);
            binding
                .shared
                .update(mode, crate::langbar::tooltip(&self.snapshot));
        }
    }

    pub(crate) fn langbar_toggle_ascii(&mut self) {
        if !self.active {
            return;
        }
        let Some(Response::Menu(model)) = self.rpc(&Request::GetMenu) else {
            return;
        };
        let Some((index, switch)) = model
            .switches
            .iter()
            .enumerate()
            .find(|(_, switch)| switch.id() == "ascii_mode")
        else {
            return;
        };
        if switch.labels.len() < 2 {
            return;
        }
        let state = (switch.active + 1) % switch.labels.len();
        if self
            .rpc(&Request::MenuAction {
                action: MenuAction::SetSwitch { index, state },
            })
            .is_some()
        {
            if let Some(Response::State(snapshot)) = self.rpc(&Request::GetState) {
                self.snapshot = snapshot;
            }
            self.refresh_after_mode_change();
            log_line(
                &self.paths,
                &format!("native indicator toggled ascii_mode state={state}"),
            );
        }
    }

    fn refresh_after_mode_change(&mut self) {
        // The menu model holds the same global Rime options. If it is open,
        // refresh it too; otherwise only publish state and update candidates.
        if self.menu.is_some() {
            if let Some(Response::Menu(model)) = self.rpc(&Request::GetMenu) {
                self.menu = Some(model);
            }
        }
        self.refresh_settings();
        self.refresh_indicator();
        self.update_candidates();
    }

    fn ensure_host(&mut self) -> bool {
        if self.host.is_some() {
            return true;
        }
        if self.host_retry_at.is_some_and(|at| Instant::now() < at) {
            return false;
        }
        self.host = crate::render_client::UiHost::spawn(self.weak_self.clone(), &self.paths);
        if self.host.is_none() {
            self.schedule_host_retry();
            return false;
        }
        self.host_retry_at = None;
        self.host_failures = 0;
        true
    }

    fn send_host(&mut self, command: &HostCommand) -> bool {
        if !self.ensure_host() {
            return false;
        }
        let ok = self.host.as_mut().map(|h| h.send(command)).unwrap_or(false);
        if !ok {
            // The helper may have been stopped by an upgrader. Drop the broken
            // pipe and retry with bounded backoff so one failed launch cannot
            // permanently disable rendering for the rest of the host process.
            self.host = None;
            self.presenter.hide();
            self.schedule_host_retry();
        }
        ok
    }

    fn schedule_host_retry(&mut self) {
        let exponent = self.host_failures.min(5);
        let delay = Duration::from_millis(200u64.saturating_mul(1u64 << exponent));
        self.host_failures = self.host_failures.saturating_add(1);
        self.host_retry_at = Some(Instant::now() + delay);
    }

    fn render_state(&mut self, evidence: CaretEvidence, caret: UiRect) -> RenderState {
        RenderState {
            snapshot: self.snapshot.clone(),
            menu: self.menu.clone(),
            menu_selected: self.menu_selected,
            scale: self.settings.candidate_scale.clamp(0.8, 1.6),
            show_comments: self.settings.show_comments,
            palette: self.settings.palette.clone(),
            // Frozen v0.8 wire semantics, including its cursor fallback, for
            // already-running older helpers. New helpers see caret_evidence
            // and never consult this field for anchor selection.
            caret: Some(caret),
            caret_evidence: Some(evidence),
            candidate_font: self.settings.candidate_font.clone(),
            candidate_font_path: self.settings.candidate_font_path.clone(),
            // Compatibility envelope for older helpers. From 0.3.0 the real
            // renderer reloads its global appearance and fonts on its own;
            // these legacy typed values are kept frozen for rolling upgrades.
            appearance_owner: APPEARANCE_OWNER_RENDERER,
            // The status menu stays on the external helper for now; only the
            // candidate surface needs the host-owned immersive presenter.
            presenter: self.host_owned_ui && self.menu.is_none(),
            protocol: RENDER_PROTOCOL,
        }
    }

    /// Returns false if the disposable helper is temporarily unavailable.
    /// There is no in-process painting fallback: rendering is always external.
    fn render_host(&mut self) -> bool {
        if !self.ensure_host() {
            return false;
        }
        let (evidence, caret, awaiting_caret) = self.observe_caret();
        if awaiting_caret {
            // Do not flash a guessed popup position while the host is still
            // answering the standard asynchronous extent request. The result
            // is posted back to our receiver window and renders this frame.
            return true;
        }
        let state = self.render_state(evidence, caret);
        self.send_host(&HostCommand::Render(state))
    }

    fn hide_menu(&mut self) {
        if self.host.is_some() {
            let _ = self.send_host(&HostCommand::HideMenu);
        }
    }

    fn hide_candidates(&mut self) {
        self.presenter.hide();
        if let Some(native) = self.native_ui.as_mut() {
            native.end();
        }
        if self.host.is_some() {
            let _ = self.send_host(&HostCommand::HideCandidate);
        }
    }

    fn active_view_wnd(&self) -> Option<HWND> {
        let context = self.context.clone().or_else(|| {
            self.thread_mgr
                .as_ref()
                .and_then(|tm| unsafe { tm.GetFocus().ok() })
                .and_then(|dim| unsafe { dim.GetTop().ok() })
        })?;
        let view = unsafe { context.GetActiveView().ok()? };
        let wnd = unsafe { view.GetWnd().ok()? };
        (!wnd.0.is_null()).then_some(wnd)
    }

    pub(crate) fn on_presenter_frame(&mut self, frame: crate::presenter::Frame) {
        if !self.active || !self.host_owned_ui {
            return;
        }
        let Some(owner) = crate::presenter::resolve_host_owner(self.active_view_wnd()) else {
            log_line(&self.paths, "presenter frame skipped: no same-process host owner");
            return;
        };
        let weak = self.weak_self.clone();
        let size = (frame.width, frame.height);
        if !self.presenter.show(owner, frame, &weak) {
            log_line(
                &self.paths,
                &format!(
                    "presenter show failed owner=0x{:x} size={}x{}",
                    owner.0 as usize,
                    size.0,
                    size.1
                ),
            );
        }
    }

    pub(crate) fn forward_presenter_pointer(&mut self, x: i32, y: i32, right: bool) {
        let button = if right {
            PresenterPointerButton::Right
        } else {
            PresenterPointerButton::Left
        };
        let _ = self.send_host(&HostCommand::PresenterPointer { x, y, button });
    }

    /// Publish the real Rime candidate page through TSF. A host that owns the
    /// candidate band returns FALSE in BeginUIElement's `pbShow`; for those
    /// hosts an external topmost HWND cannot be seen and is suppressed. Hosts
    /// that expect the TIP to draw its own UI keep the existing external path.
    fn publish_native_candidates(&mut self) -> bool {
        if self.native_ui.is_none() {
            let Some(thread_mgr) = self.thread_mgr.clone() else {
                return false;
            };
            self.native_ui = Some(crate::native_ui::NativeUi::new(
                self.weak_self.clone(),
                thread_mgr,
                &self.paths,
            ));
        }
        let Some(native) = self.native_ui.as_mut() else {
            return false;
        };
        match native.update(&self.snapshot) {
            Ok(()) => native.host_rendered(),
            Err(error) => {
                log_line(
                    &self.paths,
                    &format!("native candidate UI unavailable: {error}"),
                );
                false
            }
        }
    }

    pub(crate) fn select_native_candidate(&mut self, index: usize) {
        log_line(
            &self.paths,
            &format!("native candidate UI selected index={index}"),
        );
        self.select_candidate_index(index);
    }

    pub(crate) fn on_host_event(&mut self, event: HostEvent) {
        match event {
            HostEvent::CandidateClick { index } => {
                if self.menu.is_none() {
                    self.select_candidate_index(index);
                }
            }
            HostEvent::CandidateContext => {
                if let Some(model) = self.prepare_context_model() {
                    let sent = self.send_host(&HostCommand::ContextMenu { model });
                    log_line(
                        &self.paths,
                        &format!("ui host context menu requested sent={sent}"),
                    );
                }
            }
            HostEvent::MenuClick { hit } => {
                let hit = match hit {
                    MenuHitMsg::Schema { index } => MenuHit::Schema { index },
                    MenuHitMsg::SwitchRow { index } => MenuHit::SwitchRow { index },
                    MenuHitMsg::ActiveSwitch { index } => MenuHit::ActiveSwitch { index },
                    MenuHitMsg::SetSwitch { index, state } => MenuHit::SetSwitch { index, state },
                };
                self.dispatch_menu_hit(hit);
            }
            HostEvent::MenuClose => self.close_menu(),
            HostEvent::ContextCommand { command } => {
                log_line(&self.paths, &format!("ui host context command={command}"));
                let action = imee_core::context_menu::decode_context_command(command);
                self.finish_context_menu(action);
            }
            HostEvent::HostUnavailable { reason } => {
                log_line(&self.paths, &format!("ui host unavailable: {reason}"));
                self.host = None;
                self.presenter.hide();
                self.schedule_host_retry();
            }
            HostEvent::VoiceError { message } => {
                log_line(
                    &self.paths,
                    &format!("offline voice unavailable: {message}"),
                );
            }
            HostEvent::PresenterFrame { .. } => {
                // The renderer event reader copies shared frames and posts
                // them as ReceiverEvent::PresenterFrame; this wire form is
                // never delivered directly to Inner.
            }
            HostEvent::CaretProbeResult {
                request,
                context,
                observed,
                clipped,
                timed_out,
            } => {
                if context != self.caret_context || self.caret_probe_pending != Some(request) {
                    log_line(
                        &self.paths,
                        &format!(
                            "caret probe ignored stale request={request} context={context} current={}",
                            self.caret_context
                        ),
                    );
                    return;
                }
                self.caret_probe_pending = None;
                let usable = observed.filter(|rect| usable_raw_caret(&ui_rect_to_rect(*rect)));
                if let Some(rect) = usable {
                    self.async_caret = Some((rect, Instant::now()));
                    self.caret_probe_not_before = None;
                } else {
                    self.async_caret = None;
                    self.caret_probe_not_before = Some(Instant::now() + Duration::from_millis(180));
                }
                log_line(
                    &self.paths,
                    &format!(
                        "caret probe request={request} context={context} observed={} clipped={clipped} timed_out={timed_out}",
                        match usable {
                            Some(rect) => format!(
                                "({}, {})-({}, {})",
                                rect.left, rect.top, rect.right, rect.bottom
                            ),
                            None => "none".into(),
                        }
                    ),
                );
                if self.active
                    && self.host.is_some()
                    && (self.snapshot.status.composing || self.menu.is_some())
                {
                    let _ = self.render_host();
                }
            }
        }
    }

    pub(crate) fn has_focused_document(&self) -> bool {
        self.active && self.context.is_some()
    }

    pub(crate) fn focused_context(&self) -> Option<ITfContext> {
        self.context.clone()
    }

    pub(crate) fn commit_client_id(&self) -> u32 {
        self.client_id
    }

    pub(crate) fn port_capabilities(&self) -> u32 {
        crate::commit_sink::capabilities(self)
    }

    /// Apply one already-addressed edit through the frozen minimal document
    /// port. The only policy here is native truth: a focused document must
    /// exist, the foreground target must still match, and completion reports
    /// the real edit-session result.
    pub(crate) fn apply_document_port(
        &mut self,
        request: imee_core::tsf_port::ApplyRequest<'_>,
    ) -> u8 {
        if !self.has_focused_document() {
            return imee_core::tsf_port::STATUS_NOT_FOCUSED;
        }
        if !crate::commit_sink::foreground_matches(request.target_hwnd, request.target_pid) {
            return imee_core::tsf_port::STATUS_TARGET_CHANGED;
        }
        let status = crate::commit_sink::insert_text_with_ack(
            self,
            request.text,
            request.ticket,
            request.ack_hwnd,
        );
        log_line(
            &self.paths,
            &format!(
                "document port apply ticket={} chars={} intent={} status={status}",
                request.ticket,
                request.text.chars().count(),
                request.intent
            ),
        );
        status
    }

    /// Rime's own composition commits are the input method editing the
    /// focused document it is attached to; they are not producer submissions.
    fn insert_text(&mut self, text: &str) {
        let Some(context) = self.context.clone() else {
            log_line(&self.paths, "Rime commit skipped: no focused TSF context");
            return;
        };
        let edit = RimeInsertTextEdit {
            context: context.clone(),
            text: text.encode_utf16().collect(),
        };
        let iface: ITfEditSession = edit.into();
        let flags = TF_ES_ASYNCDONTCARE | TF_ES_READWRITE;
        match unsafe { context.RequestEditSession(self.client_id, &iface, flags) } {
            Ok(hr) if hr.is_ok() => {}
            Ok(hr) => log_line(
                &self.paths,
                &format!("Rime commit edit session failed hr={hr:?}"),
            ),
            Err(e) => log_line(
                &self.paths,
                &format!("Rime commit RequestEditSession failed: {e}"),
            ),
        }
    }

    pub fn activate(
        &mut self,
        thread_mgr: Option<&ITfThreadMgr>,
        tid: u32,
        activation_flags: u32,
    ) -> WinResult<()> {
        let Some(tm) = thread_mgr else {
            log_line(&self.paths, "activate failed: ThreadMgr is null");
            return Err(windows::core::Error::from(HRESULT(-2147467259)));
        };
        if self.active {
            self.deactivate()?;
        }
        self.refresh_settings();
        self.advance_caret_context();
        self.thread_mgr = Some(tm.clone());
        self.client_id = tid;
        let active_flags = crate::presenter::active_flags(tm);
        let app_container = crate::presenter::process_is_app_container();
        self.active = true;
        self.context = unsafe { tm.GetFocus().ok().and_then(|dim| dim.GetTop().ok()) };
        self.host_owned_ui = active_flags & TF_TMF_IMMERSIVEMODE != 0 || app_container;
        self.commit_sink = crate::commit_sink::CommitSinkWindow::spawn(self.weak_self.clone());
        if self.commit_sink.is_none() {
            log_line(&self.paths, "commit sink window unavailable");
        }
        let rc = self
            .weak_self
            .upgrade()
            .expect("text service owns its inner state");
        let source: ITfSource = match tm.cast() {
            Ok(s) => s,
            Err(e) => {
                log_line(&self.paths, &format!("activate: ITfSource cast failed {e}"));
                return Err(e);
            }
        };
        let sink: IUnknown = ThreadSink {
            inner: Rc::clone(&rc),
        }
        .into();
        let cookie = match unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &sink) } {
            Ok(c) => c,
            Err(e) => {
                log_line(
                    &self.paths,
                    &format!("activate: AdviseSink(ThreadMgrEventSink) failed {e}"),
                );
                return Err(e);
            }
        };
        self.event_cookie = cookie;
        let keystrokes: ITfKeystrokeMgr = match tm.cast() {
            Ok(k) => k,
            Err(e) => {
                log_line(
                    &self.paths,
                    &format!("activate: ITfKeystrokeMgr cast failed {e}"),
                );
                let _ = unsafe { source.UnadviseSink(cookie) };
                self.event_cookie = 0;
                return Err(e);
            }
        };
        let key_sink: ITfKeyEventSink = KeySink {
            inner: Rc::clone(&rc),
        }
        .into();
        let advise = unsafe { keystrokes.AdviseKeyEventSink(tid, &key_sink, BOOL(1)) };
        if let Err(e) = advise {
            log_line(
                &self.paths,
                &format!("activate: AdviseKeyEventSink failed {e}"),
            );
            let _ = unsafe { source.UnadviseSink(cookie) };
            self.event_cookie = 0;
            self.active = false;
            return Err(e);
        }
        match crate::langbar::register(&rc, tm, &self.paths) {
            Ok(binding) => {
                let icons = crate::langbar::is_available(&binding);
                self.langbar = Some(binding);
                log_line(
                    &self.paths,
                    &format!("native indicator item registered icons={icons}"),
                );
            }
            Err(error) => log_line(
                &self.paths,
                &format!("native indicator item unavailable: {error}"),
            ),
        }
        // Connect eagerly when the daemon is already up; never block activation on startup.
        let _ = self.ensure_client();
        if self.client.is_some() {
            if let Some(Response::State(snapshot)) = self.rpc(&Request::GetState) {
                self.snapshot = snapshot;
            }
        }
        self.refresh_indicator();
        log_line(
            &self.paths,
            &format!(
                "activated tid={tid} pid={} palette={} activationFlags=0x{activation_flags:x} activeFlags=0x{active_flags:x} appContainer={app_container} hostPresenter={}",
                std::process::id(),
                self.settings.palette,
                self.host_owned_ui
            ),
        );
        Ok(())
    }

    pub fn deactivate(&mut self) -> WinResult<()> {
        if !self.active {
            return Ok(());
        }
        self.close_menu_silent();
        self.hide_candidates();
        self.presenter.destroy();
        self.host_owned_ui = false;
        self.commit_sink = None;
        self.native_ui = None;
        if let Some(binding) = self.langbar.take() {
            binding.remove();
        }
        if let Some(tm) = self.thread_mgr.take() {
            if let Ok(km) = tm.cast::<ITfKeystrokeMgr>() {
                let _ = unsafe { km.UnadviseKeyEventSink(self.client_id) };
            }
            if self.event_cookie != 0 {
                if let Ok(src) = tm.cast::<ITfSource>() {
                    let _ = unsafe { src.UnadviseSink(self.event_cookie) };
                }
            }
        }
        if let Some(mut client) = self.client.take() {
            let _ = client.call(&Request::CancelComposition);
        }
        self.event_cookie = 0;
        self.context = None;
        self.thread_mgr = None;
        self.client_id = 0;
        self.pending_down = false;
        self.pending_up = false;
        self.snapshot = EngineSnapshot::unavailable("Rime 引擎未连接");
        self.active = false;
        self.advance_caret_context();
        log_line(&self.paths, "deactivated");
        Ok(())
    }

    fn close_menu_silent(&mut self) {
        self.hide_menu();
        self.menu = None;
    }

    pub(crate) fn cancel_composition(&mut self) {
        if self.client.is_some() {
            if let Some(Response::State(snapshot)) = self.rpc(&Request::CancelComposition) {
                self.snapshot = snapshot;
                self.refresh_indicator();
            }
        }
        self.hide_candidates();
    }

    pub fn on_thread_focus_changed(&mut self, focus: Option<&ITfContext>) {
        self.context = focus.cloned();
        self.advance_caret_context();
        self.presenter.hide();
        if focus.is_none() {
            self.close_menu_silent();
            self.cancel_composition();
        } else if self.active && self.client.is_some() {
            // Rime switches are global while each TSF host keeps its last
            // snapshot. Refresh on focus so an already-open window shows the
            // current 中/英 state immediately when the user returns to it.
            if let Some(Response::State(snapshot)) = self.rpc(&Request::GetState) {
                self.snapshot = snapshot;
                self.refresh_indicator();
            }
        }
    }

    /// Raw context identity for out-of-process caret caches. This is not an
    /// anchor policy: it only prevents observations from one focus context
    /// being mistaken for another.
    fn advance_caret_context(&mut self) {
        self.caret_context = self.caret_context.wrapping_add(1);
        self.caret_probe_seq = self.caret_probe_seq.wrapping_add(1);
        self.caret_probe_pending = None;
        self.caret_probe_not_before = None;
        self.async_caret = None;
    }

    fn test_key(&mut self, wparam: usize, lparam: isize, is_up: bool) -> bool {
        // TSF may probe the same key several times before delivering OnKeyDown.
        // Process it only once; subsequent probes simply report the cached result.
        if is_up {
            self.pending_down = false;
            if self.pending_up {
                return true;
            }
        } else {
            self.pending_up = false;
            if self.pending_down {
                return true;
            }
        }
        let eaten = self.on_key_event(wparam as u16, lparam, is_up);
        if eaten {
            if is_up {
                self.pending_up = true;
            } else {
                self.pending_down = true;
            }
        }
        eaten
    }

    fn real_key(&mut self, wparam: usize, lparam: isize, is_up: bool) -> bool {
        let pending = if is_up {
            self.pending_up
        } else {
            self.pending_down
        };
        if is_up {
            self.pending_up = false;
        } else {
            self.pending_down = false;
        }
        if pending {
            true
        } else {
            self.on_key_event(wparam as u16, lparam, is_up)
        }
    }

    fn on_key_event(&mut self, vk: u16, lparam: isize, is_up: bool) -> bool {
        if !self.active {
            return false;
        }
        // The settings GUI writes settings.json directly (theme, comments,
        // scale, font). Reload before routing every key so an already-active
        // application picks up changes without switching IMEs or reopening.
        self.refresh_settings();
        if self.context_active {
            return false;
        }
        let menu_hotkey = parse_menu_hotkey(&self.settings.menu_hotkey)
            .unwrap_or_else(MenuHotkey::ctrl_grave);
        let is_menu_hotkey = |key: crate::keys::RimeKey| {
            menu_hotkey.matches(
                key.keycode,
                key.mask & CONTROL_MASK != 0,
                key.mask & ALT_MASK != 0,
                key.mask & SHIFT_MASK != 0,
            )
        };
        if self.menu.is_some() {
            if is_up {
                return false;
            }
            if let Some(key) = keys::translate(vk, lparam, is_up)
                && is_menu_hotkey(key)
            {
                self.close_menu();
                return true;
            }
            return self.handle_menu_key(vk);
        }
        let Some(key) = keys::translate(vk, lparam, is_up) else {
            return false;
        };
        // Imee owns the configured status-panel hotkey (Ctrl+` by default);
        // the Wanxiang switcher entry in YAML never receives it.
        if !is_up && is_menu_hotkey(key) {
            self.open_menu();
            return self.menu.is_some();
        }
        if !self.ensure_client() {
            return false;
        }
        let response = self.rpc(&Request::ProcessKey {
            keycode: key.keycode,
            mask: key.mask,
        });
        match response {
            Some(Response::Key(outcome)) => {
                let eaten = outcome.consumed;
                self.apply_outcome(outcome);
                eaten
            }
            _ => false,
        }
    }

    fn apply_outcome(&mut self, outcome: KeyOutcome) {
        let had_commit = outcome
            .commit
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        self.snapshot = outcome.snapshot;
        self.refresh_indicator();
        if let Some(text) = outcome.commit {
            if !text.is_empty() {
                self.insert_text(&text);
            }
        }
        if had_commit || self.snapshot.status.composing || self.snapshot.menu.is_some() {
            self.update_candidates();
        } else {
            self.hide_candidates();
        }
    }

    fn update_candidates(&mut self) {
        if self.menu.is_some() {
            self.hide_candidates();
            return;
        }
        let snap = &self.snapshot;
        let has_candidates = snap
            .menu
            .as_ref()
            .map(|m| !m.candidates.is_empty())
            .unwrap_or(false);
        let has_preedit = snap
            .composition
            .as_ref()
            .map(|c| !c.preedit.is_empty())
            .unwrap_or(false);
        let show = snap.engine_ready && (has_candidates || (snap.status.composing && has_preedit));
        if show {
            if self.publish_native_candidates() {
                // The host drew candidates in its own band. Hide any external
                // helper frame or TSF presenter left from an earlier mode
                // without ending the native element we just published.
                self.presenter.hide();
                if self.host.is_some() {
                    let _ = self.send_host(&HostCommand::HideCandidate);
                }
            } else {
                let _ = self.render_host();
            }
        } else {
            self.hide_candidates();
        }
    }

    /// Observe raw TSF caret geometry. This shim does not choose a mouse
    /// fallback or a window-relative substitute; `imee-ui-host.exe` owns that
    /// policy so it can be updated independently of every loaded host process.
    fn observe_caret(&mut self) -> (CaretEvidence, UiRect, bool) {
        let now = Instant::now();
        let mut fresh: Option<(RECT, bool)> = None;
        let mut awaiting = false;
        if let Some((rect, at)) = self.async_caret {
            if now.saturating_duration_since(at) <= Duration::from_millis(40) {
                fresh = Some((ui_rect_to_rect(rect), false));
            }
        }
        let cooling_down = self
            .caret_probe_not_before
            .is_some_and(|not_before| now < not_before);
        if fresh.is_none()
            && !cooling_down
            && self.caret_probe_pending.is_none()
            && let Some(context) = self.context.clone()
        {
            let out = Rc::new(Cell::new(None));
            let done = Rc::new(Cell::new(false));
            let (tx, rx) = mpsc::channel::<Option<(RECT, bool)>>();
            let reader = CaretEdit {
                context: context.clone(),
                out: Rc::clone(&out),
                done: Rc::clone(&done),
                async_tx: Some(tx),
            };
            let iface: ITfEditSession = reader.into();
            let requested = unsafe {
                // TF_ES_ASYNCDONTCARE is what Weasel and other TIPs use for
                // composition positioning. Chromium/Electron, WinUI and
                // custom text stores may decline synchronous read sessions
                // while still servicing this standard asynchronous path.
                context.RequestEditSession(self.client_id, &iface, TF_ES_ASYNCDONTCARE | TF_ES_READ)
            }
            .is_ok();
            if requested && done.get() {
                // Some hosts complete ASYNCDONTCARE inline.
                fresh = out.get();
                log_line(
                    &self.paths,
                    &format!(
                        "caret probe inline context={} observed={}",
                        self.caret_context,
                        match fresh {
                            Some((rect, _)) => format!(
                                "({}, {})-({}, {})",
                                rect.left, rect.top, rect.right, rect.bottom
                            ),
                            None => "none".into(),
                        }
                    ),
                );
                if let Some((rect, _)) = fresh.filter(|(rect, _)| usable_raw_caret(rect)) {
                    let ui = rect_to_ui_rect(rect);
                    self.async_caret = Some((ui, Instant::now()));
                    self.caret_probe_not_before = None;
                } else {
                    self.async_caret = None;
                    self.caret_probe_not_before = Some(Instant::now() + Duration::from_millis(180));
                }
            } else if requested {
                self.caret_probe_seq = self.caret_probe_seq.wrapping_add(1);
                let request = self.caret_probe_seq;
                self.caret_probe_pending = Some(request);
                let receiver = self
                    .host
                    .as_ref()
                    .map(|host| host.receiver_addr())
                    .unwrap_or(0);
                let context_generation = self.caret_context;
                let paths = self.paths.clone();
                std::thread::spawn(move || {
                    let reply = rx.recv_timeout(Duration::from_millis(140)).ok();
                    let timed_out = reply.is_none();
                    let raw = reply.flatten();
                    let event = HostEvent::CaretProbeResult {
                        request,
                        context: context_generation,
                        observed: raw.map(|(rect, _)| rect_to_ui_rect(rect)),
                        clipped: raw.map(|(_, clipped)| clipped).unwrap_or(false),
                        timed_out,
                    };
                    if receiver == 0 || !crate::render_client::post_host_event(receiver, event) {
                        log_line(
                            &paths,
                            &format!(
                                "caret probe request={request} result could not reach receiver"
                            ),
                        );
                    }
                });
                // A previous real observation from this same focus generation
                // is still useful while the next one is in flight. Never use
                // a guessed pointer position for that interim frame.
                if let Some((rect, at)) = self.async_caret
                    && now.saturating_duration_since(at) <= Duration::from_millis(500)
                {
                    fresh = Some((ui_rect_to_rect(rect), false));
                } else {
                    awaiting = true;
                }
            } else {
                self.caret_probe_not_before = Some(Instant::now() + Duration::from_millis(180));
                log_line(&self.paths, "caret probe request rejected by TSF host");
            }
        } else if fresh.is_none() && self.caret_probe_pending.is_some() {
            if let Some((rect, at)) = self.async_caret
                && now.saturating_duration_since(at) <= Duration::from_millis(500)
            {
                fresh = Some((ui_rect_to_rect(rect), false));
            } else {
                awaiting = true;
            }
        }
        // Raw facts go to new renderers even when the COM call returned an
        // implausible rectangle; validation and cache ownership live there.
        let raw = fresh.map(|(rc, clipped)| {
            (
                UiRect {
                    left: rc.left,
                    top: rc.top,
                    right: rc.right,
                    bottom: rc.bottom,
                },
                clipped,
            )
        });
        // Frozen v0.8 legacy projection for helpers already present in old
        // host processes. It intentionally preserves the old fallback rules.
        if let Some((rc, _)) = fresh {
            if rc.right >= rc.left && rc.bottom >= rc.top && rc.left > -10000 && rc.top > -10000 {
                self.last_caret = Some(rc);
            }
        }
        let legacy = self
            .last_caret
            .map(|rc| UiRect {
                left: rc.left,
                top: rc.top,
                right: rc.right,
                bottom: rc.bottom,
            })
            .unwrap_or_else(|| {
                let mut p = windows::Win32::Foundation::POINT::default();
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
                }
                UiRect {
                    left: p.x,
                    top: p.y,
                    right: p.x,
                    bottom: p.y,
                }
            });
        let evidence = CaretEvidence {
            observed: raw.as_ref().map(|(rc, _)| *rc),
            clipped: raw.map(|(_, clipped)| clipped).unwrap_or(false),
            context: self.caret_context,
        };
        (evidence, legacy, awaiting)
    }

    fn select_candidate_index(&mut self, index: usize) {
        match self.rpc(&Request::SelectCandidate { on_page: index }) {
            Some(Response::Key(outcome)) => self.apply_outcome(outcome),
            _ => {}
        }
    }

    fn prepare_context_model(&mut self) -> Option<MenuModel> {
        let Some(Response::Menu(model)) = self.rpc(&Request::GetMenu) else {
            return None;
        };
        self.context_active = true;
        Some(model)
    }

    /// Second phase, after the native menu returned. Reacquire the state only
    /// now to apply the selected action.
    pub fn finish_context_menu(&mut self, action: Option<ContextAction>) {
        self.context_active = false;
        self.run_context_action(action);
    }

    fn run_context_action(&mut self, action: Option<ContextAction>) {
        match action {
            None => {}
            Some(ContextAction::OpenPanel) => self.open_menu(),
            Some(ContextAction::OpenSettings) => self.open_settings(),
            Some(ContextAction::RestartEngine) => {
                // The native menu was invoked while composing: discard only
                // this uncommitted preedit, committed text is already in the app.
                self.cancel_composition();
                self.snapshot = EngineSnapshot::unavailable("正在重启 Rime 引擎，请稍候重新输入…");
                self.refresh_indicator();
                let paths = self.paths.clone();
                let engine_exe = locate_engine_exe();
                // Do not send the next keystroke into the old pipe while the
                // worker is stopping it. The next key reconnects (or starts the
                // newly located daemon) through ensure_client.
                self.client = None;
                self.spawn_attempted = false;
                log_line(
                    &paths,
                    "engine restart requested from candidate context menu",
                );
                std::thread::spawn(move || {
                    match restart_daemon_with(
                        &paths,
                        engine_exe.as_deref(),
                        Duration::from_secs(15),
                        Duration::from_secs(45),
                    ) {
                        Ok((old, new)) => log_line(
                            &paths,
                            &format!("engine restarted old_pid={old:?} new_pid={new}"),
                        ),
                        Err(e) => log_line(&paths, &format!("engine restart failed: {e}")),
                    }
                });
            }
            Some(ContextAction::ReloadFrontend) => self.reload_frontend(),
            Some(ContextAction::VoiceInput) => {
                let Some(receiver) = self.host.as_ref().map(|h| h.receiver_addr()) else {
                    return;
                };
                self.cancel_composition();
                let paths = self.paths.clone();
                log_line(&paths, "offline voice capture started");
                std::thread::spawn(move || {
                    let exe = std::env::var_os("IMEE_VOICE_WORKER_EXE")
                        .map(PathBuf::from)
                        .filter(|p| p.is_file())
                        .or_else(|| {
                            locate_bundled_binary(&["imee-voice-worker.exe", "imee-voice-worker"])
                        });
                    let Some(exe) = exe else {
                        let message =
                            "找不到 imee-voice-worker.exe，请重新安装或修复 Imee。".to_string();
                        log_line(&paths, &format!("offline voice unavailable: {message}"));
                        unsafe {
                            let raw = Box::into_raw(Box::new(HostEvent::VoiceError { message }));
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                HWND(receiver as *mut _),
                                0x8000 + 310,
                                WPARAM(0),
                                LPARAM(raw as isize),
                            );
                        }
                        return;
                    };
                    let event = match std::process::Command::new(&exe)
                        .arg("listen")
                        .arg("--commit")
                        .arg("--home")
                        .arg(&paths.home)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped())
                        .creation_flags(0x08000000)
                        .output()
                    {
                        Ok(output) => {
                            let stdout = String::from_utf8_lossy(&output.stdout);
                            match imee_core::voice_local::parse_worker_reply(&stdout) {
                                Ok(reply) if !reply.text.trim().is_empty() => {
                                    let committed = reply.committed == Some(true);
                                    log_line(
                                        &paths,
                                        &format!(
                                            "local sherpa voice ok load={:.0}ms capture={:.0}ms infer={:.0}ms total={:.0}ms chars={} committed={committed}",
                                            reply.model_load_ms.unwrap_or_default(),
                                            reply.capture_ms.unwrap_or_default(),
                                            reply.inference_ms.unwrap_or_default(),
                                            reply.total_ms.unwrap_or_default(),
                                            reply.text.chars().count()
                                        ),
                                    );
                                    if committed {
                                        return;
                                    }
                                    HostEvent::VoiceError {
                                        message: format!(
                                            "语音文字未写入：{}",
                                            reply
                                                .commit_status
                                                .unwrap_or_else(|| "目标未确认写入".into())
                                        ),
                                    }
                                }
                                Ok(_) => HostEvent::VoiceError {
                                    message: "SenseVoice 没有返回可提交的文字。".into(),
                                },
                                Err(message) => {
                                    let stderr = String::from_utf8_lossy(&output.stderr);
                                    let detail = if message.trim().is_empty() {
                                        stderr.trim().chars().take(300).collect()
                                    } else {
                                        message
                                    };
                                    HostEvent::VoiceError { message: detail }
                                }
                            }
                        }
                        Err(e) => HostEvent::VoiceError {
                            message: format!("无法启动本地语音 worker：{e}"),
                        },
                    };
                    unsafe {
                        let raw = Box::into_raw(Box::new(event));
                        if windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                            HWND(receiver as *mut _),
                            0x8000 + 310,
                            WPARAM(0),
                            LPARAM(raw as isize),
                        )
                        .is_err()
                        {
                            drop(Box::from_raw(raw));
                        }
                    }
                });
            }
            Some(ContextAction::SetSwitch { index, state }) => {
                let response = self.rpc(&Request::MenuAction {
                    action: MenuAction::SetSwitch { index, state },
                });
                if response.is_some() {
                    if let Some(Response::State(snapshot)) = self.rpc(&Request::GetState) {
                        self.snapshot = snapshot;
                        self.refresh_indicator();
                    }
                    self.refresh_settings();
                    self.update_candidates();
                }
            }
        }
    }

    pub(crate) fn open_settings(&self) {
        match launch_settings_window() {
            Ok(()) => log_line(&self.paths, "settings opened from TSF action"),
            Err(error) => log_line(&self.paths, &error),
        }
    }

    fn reload_frontend(&mut self) {
        self.close_menu_silent();
        self.hide_candidates();
        self.refresh_settings();
        // Drop the current engine session; the next key reconnects to the
        // engine with a fresh Rime session and replays persisted switches.
        self.client = None;
        self.spawn_attempted = false;
        self.snapshot = EngineSnapshot::unavailable("界面与配置已重载，输入后自动重连引擎…");
        self.refresh_indicator();
        log_line(
            &self.paths,
            &format!(
                "frontend reloaded palette={} scale={} comments={}",
                self.settings.palette,
                self.settings.candidate_scale.clamp(0.8, 1.6),
                self.settings.show_comments
            ),
        );
    }

    pub fn open_menu(&mut self) {
        if self.menu.is_some() {
            self.close_menu();
            return;
        }
        self.hide_candidates();
        let response = self.rpc(&Request::GetMenu);
        if let Some(Response::Menu(model)) = response {
            let switch_count = model.switches.len();
            self.menu_selected = if switch_count > 0 {
                model.schemas.len()
            } else {
                0
            };
            self.menu = Some(model);
            let _ = self.render_host();
        }
    }

    pub fn close_menu(&mut self) {
        self.hide_menu();
        self.menu = None;
        self.update_candidates();
    }

    fn menu_item_count(&self) -> usize {
        self.menu
            .as_ref()
            .map(|m| m.schemas.len() + m.switches.len())
            .unwrap_or(0)
    }

    fn handle_menu_key(&mut self, vk: u16) -> bool {
        let count = self.menu_item_count();
        if count == 0 {
            self.close_menu();
            return false;
        }
        match vk {
            0x1B => {
                self.close_menu();
                true
            }
            0x26 => {
                self.menu_selected = (self.menu_selected + count - 1) % count;
                self.redraw_menu();
                true
            }
            0x28 => {
                self.menu_selected = (self.menu_selected + 1) % count;
                self.redraw_menu();
                true
            }
            0x24 => {
                self.menu_selected = 0;
                self.redraw_menu();
                true
            }
            0x23 => {
                self.menu_selected = count - 1;
                self.redraw_menu();
                true
            }
            0x0D | 0x20 => {
                self.activate_menu_selection(None);
                true
            }
            0x25 | 0x27 => {
                let schemas = self.menu.as_ref().map(|m| m.schemas.len()).unwrap_or(0);
                if self.menu_selected >= schemas {
                    let idx = self.menu_selected - schemas;
                    let delta: isize = if vk == 0x27 { 1 } else { -1 };
                    self.activate_menu_selection(Some((idx, delta)));
                }
                true
            }
            _ => {
                self.close_menu();
                false
            }
        }
    }

    fn redraw_menu(&mut self) {
        let _ = self.render_host();
    }

    fn activate_menu_selection(&mut self, switch_step: Option<(usize, isize)>) {
        let Some(model) = self.menu.clone() else {
            return;
        };
        let schemas = model.schemas.len();
        if let Some((idx, delta)) = switch_step {
            if let Some(sw) = model.switches.get(idx) {
                let len = sw.labels.len().max(1) as isize;
                let next = ((sw.active as isize + delta).rem_euclid(len)) as usize;
                self.menu_set_switch(idx, Some(next));
            }
            return;
        }
        if self.menu_selected < schemas {
            if let Some(schema) = model.schemas.get(self.menu_selected) {
                if !schema.active {
                    self.menu_select_schema(schema.id.clone());
                }
            }
        } else {
            let idx = self.menu_selected - schemas;
            self.menu_cycle_switch(idx);
        }
    }

    fn set_menu_response(&mut self, response: Option<Response>) {
        if let Some(Response::Menu(model)) = response {
            let count = model.schemas.len() + model.switches.len();
            if count > 0 {
                self.menu_selected = self.menu_selected.min(count - 1);
            }
            self.menu = Some(model);
        }
        if let Some(Response::State(snapshot)) = self.rpc(&Request::GetState) {
            self.snapshot = snapshot;
            self.refresh_indicator();
        }
        let _ = self.render_host();
    }

    fn menu_select_schema(&mut self, id: String) {
        let response = self.rpc(&Request::MenuAction {
            action: MenuAction::SelectSchema { id },
        });
        self.set_menu_response(response);
    }

    fn menu_cycle_switch(&mut self, index: usize) {
        let response = self.rpc(&Request::MenuAction {
            action: MenuAction::CycleSwitch { index },
        });
        self.set_menu_response(response);
    }

    fn menu_set_switch(&mut self, index: usize, state: Option<usize>) {
        let response = match state {
            Some(state) => self.rpc(&Request::MenuAction {
                action: MenuAction::SetSwitch { index, state },
            }),
            None => self.rpc(&Request::MenuAction {
                action: MenuAction::CycleSwitch { index },
            }),
        };
        self.set_menu_response(response);
    }

    fn dispatch_menu_hit(&mut self, hit: MenuHit) {
        let schemas = self.menu.as_ref().map(|m| m.schemas.len()).unwrap_or(0);
        match hit {
            MenuHit::Schema { index } => {
                self.menu_selected = index.min(self.menu_item_count().saturating_sub(1));
                self.redraw_menu();
                if let Some(schema) = self
                    .menu
                    .as_ref()
                    .and_then(|m| m.schemas.get(index))
                    .cloned()
                {
                    if !schema.active {
                        self.menu_select_schema(schema.id);
                    }
                }
            }
            MenuHit::SetSwitch { index, state } => {
                self.menu_selected = schemas + index;
                self.menu_set_switch(index, Some(state));
            }
            MenuHit::SwitchRow { index } => {
                self.menu_selected = schemas + index;
                self.menu_cycle_switch(index);
            }
            MenuHit::ActiveSwitch { index } => {
                self.menu_selected = schemas + index;
                self.redraw_menu();
            }
        }
    }
}

#[implement(ITfTextInputProcessorEx)]
pub struct TextService {
    inner: Rc<RefCell<Inner>>,
}

impl TextService {
    pub fn new() -> Self {
        Self {
            inner: Inner::new(),
        }
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> WinResult<()> {
        self.inner.borrow_mut().activate(ptim, tid, 0)
    }
    fn Deactivate(&self) -> WinResult<()> {
        self.inner.borrow_mut().deactivate()
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, ptim: Option<&ITfThreadMgr>, tid: u32, dwflags: u32) -> WinResult<()> {
        self.inner.borrow_mut().activate(ptim, tid, dwflags)
    }
}

#[implement(ITfThreadMgrEventSink)]
struct ThreadSink {
    inner: Rc<RefCell<Inner>>,
}

impl ITfThreadMgrEventSink_Impl for ThreadSink_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Option<&ITfDocumentMgr>) -> WinResult<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _pdim: Option<&ITfDocumentMgr>) -> WinResult<()> {
        Ok(())
    }
    fn OnSetFocus(
        &self,
        pdimfocus: Option<&ITfDocumentMgr>,
        _pdimprevfocus: Option<&ITfDocumentMgr>,
    ) -> WinResult<()> {
        let top = pdimfocus.and_then(|dim| unsafe { dim.GetTop().ok() });
        // Focus notifications can be re-entrant while a nested Win32 menu or
        // another TSF callback owns the state. Never panic across `extern
        // "system"` (that aborts the host application); defer this transient
        // notification instead. Normal focus changes always acquire the cell.
        match self.inner.try_borrow_mut() {
            Ok(mut inner) => inner.on_thread_focus_changed(top.as_ref()),
            Err(_) => {}
        }
        Ok(())
    }
    fn OnPushContext(&self, _pic: Option<&ITfContext>) -> WinResult<()> {
        Ok(())
    }
    fn OnPopContext(&self, _pic: Option<&ITfContext>) -> WinResult<()> {
        Ok(())
    }
}

#[implement(ITfKeyEventSink)]
struct KeySink {
    inner: Rc<RefCell<Inner>>,
}

impl ITfKeyEventSink_Impl for KeySink_Impl {
    fn OnSetFocus(&self, fforeground: BOOL) -> WinResult<()> {
        if !fforeground.as_bool() {
            let inner = Rc::clone(&self.inner);
            let _ = catch_unwind(AssertUnwindSafe(|| {
                let mut guarded = inner.borrow_mut();
                guarded.close_menu_silent();
                guarded.cancel_composition();
            }));
        }
        Ok(())
    }
    fn OnTestKeyDown(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> WinResult<BOOL> {
        Ok(BOOL(i32::from(guarded_key(
            &self.inner,
            wparam,
            lparam,
            false,
            true,
        ))))
    }
    fn OnTestKeyUp(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> WinResult<BOOL> {
        Ok(BOOL(i32::from(guarded_key(
            &self.inner,
            wparam,
            lparam,
            true,
            true,
        ))))
    }
    fn OnKeyDown(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> WinResult<BOOL> {
        Ok(BOOL(i32::from(guarded_key(
            &self.inner,
            wparam,
            lparam,
            false,
            false,
        ))))
    }
    fn OnKeyUp(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> WinResult<BOOL> {
        Ok(BOOL(i32::from(guarded_key(
            &self.inner,
            wparam,
            lparam,
            true,
            false,
        ))))
    }
    fn OnPreservedKey(&self, _pic: Option<&ITfContext>, _rguid: *const GUID) -> WinResult<BOOL> {
        Ok(BOOL(0))
    }
}

/// A bug in a candidate popup must never take down the application hosting an IME.
/// Panics are contained at the COM boundary, logged, and the key is passed through.
fn guarded_key(
    inner: &Rc<RefCell<Inner>>,
    wparam: WPARAM,
    lparam: LPARAM,
    is_up: bool,
    test: bool,
) -> bool {
    match catch_unwind(AssertUnwindSafe(|| {
        let mut state = inner.borrow_mut();
        if test {
            state.test_key(wparam.0, lparam.0, is_up)
        } else {
            state.real_key(wparam.0, lparam.0, is_up)
        }
    })) {
        Ok(eaten) => eaten,
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".into());
            let paths = inner
                .try_borrow()
                .map(|s| s.paths.clone())
                .unwrap_or_else(|_| AppPaths::discover());
            log_line(
                &paths,
                &format!("PANIC in key handler (contained): {message}"),
            );
            false
        }
    }
}

#[implement(ITfEditSession)]
struct RimeInsertTextEdit {
    context: ITfContext,
    text: Vec<u16>,
}

impl ITfEditSession_Impl for RimeInsertTextEdit_Impl {
    fn DoEditSession(&self, ec: u32) -> WinResult<()> {
        if self.text.is_empty() {
            return Ok(());
        }
        let insert: ITfInsertAtSelection = self.context.cast()?;
        let range = unsafe {
            insert.InsertTextAtSelection(ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), &self.text)?
        };
        drop(range);
        Ok(())
    }
}

#[implement(ITfEditSession)]
struct CaretEdit {
    context: ITfContext,
    out: Rc<Cell<Option<(RECT, bool)>>>,
    done: Rc<Cell<bool>>,
    /// Present for asynchronous probes. The watcher thread forwards the
    /// result to our UI-thread receiver without borrowing `Inner` here.
    async_tx: Option<mpsc::Sender<Option<(RECT, bool)>>>,
}

impl ITfEditSession_Impl for CaretEdit_Impl {
    fn DoEditSession(&self, ec: u32) -> WinResult<()> {
        let mut selections = [TF_SELECTION::default()];
        let mut fetched = 0u32;
        let got = unsafe {
            self.context
                .GetSelection(ec, TF_DEFAULT_SELECTION, &mut selections, &mut fetched)
        };
        let mut rect = None;
        if got.is_ok() && fetched > 0 {
            if let Some(range) = selections[0].range.as_ref() {
                if let Ok(view) = unsafe { self.context.GetActiveView() } {
                    let query = |target: &ITfRange| -> Option<(RECT, bool)> {
                        let mut rc = RECT::default();
                        let mut clipped = BOOL(0);
                        if unsafe { view.GetTextExt(ec, target, &mut rc, &mut clipped) }.is_ok()
                            && usable_raw_caret(&rc)
                        {
                            Some((rc, clipped.as_bool()))
                        } else {
                            None
                        }
                    };
                    // Prefer the collapsed insertion end. Some hosts return a
                    // full selection box or fail for a non-empty range even
                    // though the caret extent is available. Fall back to the
                    // original range and then the collapsed start for hosts
                    // that only implement one of these forms.
                    if let Ok(caret) = unsafe { range.Clone() } {
                        if unsafe { caret.Collapse(ec, TF_ANCHOR_END) }.is_ok() {
                            rect = query(&caret);
                        }
                    }
                    if rect.is_none() {
                        rect = query(range);
                    }
                    if rect.is_none() {
                        if let Ok(caret) = unsafe { range.Clone() } {
                            if unsafe { caret.Collapse(ec, TF_ANCHOR_START) }.is_ok() {
                                rect = query(&caret);
                            }
                        }
                    }
                }
            }
        }
        // TF_SELECTION owns its range pointer in a ManuallyDrop; release it explicitly.
        unsafe { std::mem::ManuallyDrop::drop(&mut selections[0].range) };
        self.out.set(rect);
        self.done.set(true);
        if let Some(tx) = &self.async_tx {
            let _ = tx.send(rect);
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
pub(crate) struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Option<&IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> WinResult<()> {
        if punkouter.is_some() {
            return Err(windows::core::Error::from(HRESULT(0x80040110u32 as i32))); // CLASS_E_NOAGGREGATION
        }
        if ppvobject.is_null() {
            return Err(windows::core::Error::from(HRESULT(0x80004003u32 as i32)));
        }
        let service = TextService::new();
        let unknown: IUnknown = service.into();
        let hr = unsafe { unknown.query(riid, ppvobject) };
        if hr.is_ok() {
            Ok(())
        } else {
            Err(windows::core::Error::from(hr))
        }
    }
    fn LockServer(&self, _flock: BOOL) -> WinResult<()> {
        Ok(())
    }
}

fn locate_engine_exe() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("IMEE_ENGINE_EXE") {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some(p);
        }
    }
    locate_bundled_binary(&["imee-engine.exe", "imee-engine"])
}

/// Installed TSF DLLs live in System32/SysWOW64, while their companion
/// executables remain in the chosen installation directory. Resolve that
/// directory first (recorded by the elevated registrar), then fall back to the
/// DLL directory for unpackaged development builds.
pub(crate) fn locate_bundled_binary(names: &[&str]) -> Option<PathBuf> {
    let installed = imee_core::tsf_install::install_dir();
    let local = module_dir();
    for dir in [installed, local].into_iter().flatten() {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Launch the installed settings UI without requiring an engine session, an
/// active composition, candidate popup, or a borrow of `Inner`. This is used
/// by shell actions such as right-clicking the native indicator at any time.
pub(crate) fn launch_settings_window() -> std::result::Result<(), String> {
    let exe = locate_bundled_binary(&["imee.exe", "imee"])
        .ok_or_else(|| "open settings skipped: imee.exe not found".to_string())?;
    std::process::Command::new(exe)
        .arg("--page")
        .arg("menus")
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("open settings failed: {error}"))
}

pub(crate) fn module_dir() -> Option<PathBuf> {
    let mut module = HMODULE(ptr::null_mut());
    let addr = module_dir as *const () as *const u16;
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(addr),
            &mut module,
        )
        .ok()?;
    }
    let mut buf = vec![0u16; 32768];
    let len = unsafe { GetModuleFileNameW(module, &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    buf.truncate(len);
    let path = PathBuf::from(OsString::from_wide(&buf));
    path.parent().map(|p| p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_caret_accepts_zero_width_and_rejects_inverted_or_empty() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        assert!(usable_raw_caret(&rect(742, 180, 742, 212)));
        assert!(usable_raw_caret(&rect(742, 180, 745, 212)));
        assert!(!usable_raw_caret(&rect(0, 0, 0, 0)));
        assert!(!usable_raw_caret(&rect(742, 212, 742, 180)));
        assert!(!usable_raw_caret(&rect(745, 180, 742, 212)));
    }
}
