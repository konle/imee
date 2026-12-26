//! Native Windows language-bar / input-indicator item.
//!
//! Windows 11's input indicator consumes the same TSF primitives as the
//! classic language bar: a visible `GUID_LBI_INPUTMODE` button added through
//! `ITfLangBarItemMgr`, an `ITfSource` connection point for the manager's
//! `ITfLangBarItemSink`, and input-mode compartments. The item is deliberately
//! stateless about Rime: it renders a mode snapshot supplied by `Inner`.

use crate::CLSID_TEXT_SERVICE;
use crate::service::Inner;
use imee_core::brand_icon::{BrandIconSet, BrandMode};
use imee_core::config::AppPaths;
use imee_core::protocol::EngineSnapshot;
use imee_core::IME_NAME;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use windows::Win32::UI::TextServices::{
    GUID_LBI_INPUTMODE, ITfLangBarItem, ITfLangBarItem_Impl, ITfLangBarItemButton,
    ITfLangBarItemButton_Impl, ITfLangBarItemMgr, ITfLangBarItemSink, ITfSource, ITfSource_Impl,
    TF_LANGBARITEMINFO, TF_LBI_CLK_LEFT, TF_LBI_CLK_RIGHT, TF_LBI_ICON, TF_LBI_STATUS,
    TF_LBI_STATUS_HIDDEN, TF_LBI_STYLE_BTN_BUTTON, TF_LBI_STYLE_SHOWNINTRAY, TF_LBI_TOOLTIP,
};
use windows::core::{BSTR, GUID, HRESULT, IUnknown, Interface, Result as WinResult, implement};

pub(crate) struct LangBarBinding {
    pub manager: ITfLangBarItemMgr,
    pub item: ITfLangBarItemButton,
    pub shared: Rc<LangBarShared>,
}

impl LangBarBinding {
    pub fn remove(&self) {
        if let Ok(item) = self.item.cast::<ITfLangBarItem>() {
            let _ = unsafe { self.manager.RemoveItem(&item) };
        }
    }
}

pub(crate) struct LangBarShared {
    icons: BrandIconSet,
    mode: Cell<BrandMode>,
    tooltip: RefCell<String>,
    visible: Cell<bool>,
    sink: RefCell<Option<(u32, ITfLangBarItemSink)>>,
    diagnostics: PathBuf,
}

impl LangBarShared {
    fn new(paths: &AppPaths) -> Self {
        Self {
            icons: BrandIconSet::new(),
            mode: Cell::new(BrandMode::Inactive),
            tooltip: RefCell::new(IME_NAME.into()),
            visible: Cell::new(true),
            sink: RefCell::new(None),
            diagnostics: paths.logs.join("indicator.log"),
        }
    }

    fn diag(&self, message: &str) {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.diagnostics)
        {
            let _ = writeln!(file, "[indicator:{secs}] {message}");
        }
    }

    pub fn update(&self, mode: BrandMode, tooltip: String) {
        let mode_changed = self.mode.replace(mode) != mode;
        let tooltip_changed = {
            let mut current = self.tooltip.borrow_mut();
            if *current != tooltip {
                *current = tooltip;
                true
            } else {
                false
            }
        };
        if mode_changed || tooltip_changed {
            let mut flags = 0u32;
            if mode_changed {
                flags |= TF_LBI_ICON;
            }
            if tooltip_changed {
                flags |= TF_LBI_TOOLTIP;
            }
            self.diag(&format!("mode={mode:?} notify_flags=0x{flags:x}"));
            self.notify(flags);
        }
    }

    /// Notify the manager's sink. Never re-enter `Inner`: GetIcon and
    /// GetTooltipString read only this shared state.
    fn notify(&self, flags: u32) {
        if let Some((_, sink)) = self.sink.borrow().as_ref() {
            let result = unsafe { sink.OnUpdate(flags) };
            if let Err(error) = result {
                self.diag(&format!("sink OnUpdate(0x{flags:x}) failed: {error}"));
            }
        } else {
            self.diag(&format!(
                "mode update queued before sink advice flags=0x{flags:x}"
            ));
        }
    }
}

pub(crate) fn tooltip(snapshot: &EngineSnapshot) -> String {
    if !snapshot.engine_ready {
        return format!("{IME_NAME} · 引擎未就绪");
    }
    let schema = snapshot.status.schema_name.trim();
    let mode = if snapshot.status.ascii_mode {
        "英文"
    } else {
        "中文"
    };
    if schema.is_empty() {
        format!("{IME_NAME} · {mode}")
    } else {
        format!("{IME_NAME} · {schema} · {mode}")
    }
}

#[implement(ITfLangBarItemButton, ITfSource)]
pub(crate) struct LangBarItem {
    inner: Weak<RefCell<Inner>>,
    shared: Rc<LangBarShared>,
}

impl ITfLangBarItem_Impl for LangBarItem_Impl {
    fn GetInfo(&self, pinfo: *mut TF_LANGBARITEMINFO) -> WinResult<()> {
        if pinfo.is_null() {
            return Err(windows::core::Error::from(HRESULT(0x80004003u32 as i32)));
        }
        let mut info = TF_LANGBARITEMINFO {
            clsidService: CLSID_TEXT_SERVICE,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
            ulSort: 0,
            szDescription: [0u16; 32],
        };
        for (dst, unit) in info
            .szDescription
            .iter_mut()
            .zip(IME_NAME.encode_utf16())
        {
            *dst = unit;
        }
        unsafe { pinfo.write(info) };
        Ok(())
    }

    fn GetStatus(&self) -> WinResult<u32> {
        if self.shared.visible.get() {
            Ok(0)
        } else {
            Ok(TF_LBI_STATUS_HIDDEN)
        }
    }

    fn Show(&self, fshow: windows::Win32::Foundation::BOOL) -> WinResult<()> {
        let visible = fshow.as_bool();
        if self.shared.visible.replace(visible) != visible {
            self.shared.diag(&format!("Show({visible})"));
            self.shared.notify(TF_LBI_STATUS);
        }
        Ok(())
    }

    fn GetTooltipString(&self) -> WinResult<BSTR> {
        Ok(BSTR::from(self.shared.tooltip.borrow().clone()))
    }
}

impl ITfLangBarItemButton_Impl for LangBarItem_Impl {
    fn OnClick(
        &self,
        click: windows::Win32::UI::TextServices::TfLBIClick,
        _pt: &windows::Win32::Foundation::POINT,
        _prcarea: *const windows::Win32::Foundation::RECT,
    ) -> WinResult<()> {
        if click == TF_LBI_CLK_RIGHT {
            // Settings is independent of Rime/composition/candidate state and
            // does not borrow `Inner`, so right-click works even while another
            // TSF callback owns the cell or the engine is still starting.
            let result = crate::service::launch_settings_window();
            self.shared.diag(&format!(
                "OnClick right -> settings launched={}",
                result.is_ok()
            ));
            return Ok(());
        }
        if click != TF_LBI_CLK_LEFT {
            return Ok(());
        }
        self.shared.diag("OnClick left -> toggle ascii mode");
        if let Some(inner) = self.inner.upgrade() {
            // The shell can deliver hotkeys/menu callbacks while another TSF
            // callback owns the cell. Skip this click instead of panicking in
            // a COM callback; the next key or click sees consistent state.
            if let Ok(mut inner) = inner.try_borrow_mut() {
                inner.langbar_toggle_ascii();
            }
        }
        Ok(())
    }

    fn InitMenu(&self, pmenu: Option<&windows::Win32::UI::TextServices::ITfMenu>) -> WinResult<()> {
        // Buttons normally receive right-click through OnClick. Populate the
        // manager-provided menu as well for shells that bridge BTN_BUTTON
        // right-clicks through the language-bar menu protocol.
        let Some(menu) = pmenu else {
            return Ok(());
        };
        for (id, label) in [(1u32, "切换中 / 英文"), (2, "打开 Imee 设置…")] {
            let text: Vec<u16> = label.encode_utf16().collect();
            let _ = unsafe {
                menu.AddMenuItem(
                    id,
                    windows::Win32::UI::WindowsAndMessaging::MF_STRING.0,
                    None,
                    None,
                    &text,
                    std::ptr::null_mut(),
                )
            };
        }
        Ok(())
    }

    fn OnMenuSelect(&self, wid: u32) -> WinResult<()> {
        if wid == 2 {
            let result = crate::service::launch_settings_window();
            self.shared.diag(&format!(
                "OnMenuSelect settings launched={}",
                result.is_ok()
            ));
        } else if wid == 1 {
            self.shared.diag("OnMenuSelect toggle ascii mode");
            if let Some(inner) = self.inner.upgrade() {
                if let Ok(mut inner) = inner.try_borrow_mut() {
                    inner.langbar_toggle_ascii();
                }
            }
        }
        Ok(())
    }

    fn GetIcon(&self) -> WinResult<windows::Win32::UI::WindowsAndMessaging::HICON> {
        let mode = self.shared.mode.get();
        self.shared.diag(&format!("GetIcon mode={mode:?}"));
        Ok(self.shared.icons.copy_handle(mode).unwrap_or_default())
    }

    fn GetText(&self) -> WinResult<BSTR> {
        Ok(BSTR::new())
    }
}

impl ITfSource_Impl for LangBarItem_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Option<&IUnknown>) -> WinResult<u32> {
        let Some(sink) = punk else {
            return Err(windows::core::Error::from(HRESULT(0x80070057u32 as i32)));
        };
        if riid.is_null() || unsafe { *riid } != ITfLangBarItemSink::IID {
            return Err(windows::core::Error::from(HRESULT(0x80040202u32 as i32)));
        }
        let typed: ITfLangBarItemSink = sink.cast()?;
        let mut slot = self.shared.sink.borrow_mut();
        if slot.is_some() {
            return Err(windows::core::Error::from(HRESULT(0x80040201u32 as i32)));
        }
        let cookie = 1;
        *slot = Some((cookie, typed));
        self.shared.diag("manager advised ITfLangBarItemSink");
        Ok(cookie)
    }

    fn UnadviseSink(&self, cookie: u32) -> WinResult<()> {
        let mut slot = self.shared.sink.borrow_mut();
        match slot.as_ref() {
            Some((id, _)) if *id == cookie => {
                slot.take();
                Ok(())
            }
            _ => Err(windows::core::Error::from(HRESULT(0x80040200u32 as i32))),
        }
    }
}

/// Query the per-thread language-bar manager on the activation thread and
/// register the IME mode button. Failure is non-fatal: typing and the branded
/// notification-area fallback remain available independently.
pub(crate) fn register(
    inner: &Rc<RefCell<Inner>>,
    tm: &windows::Win32::UI::TextServices::ITfThreadMgr,
    paths: &AppPaths,
) -> WinResult<LangBarBinding> {
    let manager: ITfLangBarItemMgr = tm.cast()?;
    let shared = Rc::new(LangBarShared::new(paths));
    let item: ITfLangBarItemButton = LangBarItem {
        inner: Rc::downgrade(inner),
        shared: Rc::clone(&shared),
    }
    .into();
    let generic: ITfLangBarItem = item.cast()?;
    unsafe { manager.AddItem(&generic) }?;
    shared.diag("AddItem succeeded for GUID_LBI_INPUTMODE");
    Ok(LangBarBinding {
        manager,
        item,
        shared,
    })
}

pub(crate) fn is_available(binding: &LangBarBinding) -> bool {
    binding.shared.icons.is_complete()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_brand_is_imee_while_active_schema_remains_descriptive() {
        let mut snapshot = EngineSnapshot::default();
        assert_eq!(tooltip(&snapshot), "Imee 输入法 · 引擎未就绪");
        snapshot.engine_ready = true;
        assert_eq!(tooltip(&snapshot), "Imee 输入法 · 中文");
        snapshot.status.ascii_mode = true;
        assert_eq!(tooltip(&snapshot), "Imee 输入法 · 英文");
        // A third-party lexicon may truthfully identify the active schema in
        // status details, but it never becomes part of Imee's product name.
        snapshot.status.schema_name = "万象拼音PRO".into();
        snapshot.status.ascii_mode = false;
        let named = tooltip(&snapshot);
        assert!(named.starts_with("Imee 输入法 · "));
        assert!(named.ends_with(" · 万象拼音PRO · 中文"));
        assert!(!named.contains("Imee 万象"));
    }
}
