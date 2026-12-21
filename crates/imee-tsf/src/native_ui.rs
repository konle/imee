//! Native TSF candidate presentation for hosts that own their candidate UI.
//!
//! Windows 11 shell surfaces (Search, Start and other immersive hosts) render
//! candidates in their own composition band. A desktop topmost HWND cannot
//! appear above that band. These hosts consume the standard TSF
//! ITfCandidateListUIElement contract instead. The external renderer remains
//! the presentation owner for ordinary desktop hosts, where its theme, fonts
//! and hit testing stay unchanged.

use crate::service::{Inner, log_line};
use imee_core::config::AppPaths;
use imee_core::protocol::EngineSnapshot;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{BOOL, LPARAM, WPARAM};
use windows::Win32::UI::TextServices::{
    ITfCandidateListUIElement_Impl, ITfCandidateListUIElementBehavior,
    ITfCandidateListUIElementBehavior_Impl, ITfIntegratableCandidateListUIElement,
    ITfIntegratableCandidateListUIElement_Impl, ITfThreadMgr, ITfUIElement, ITfUIElement_Impl,
    ITfUIElementMgr, STYLE_ACTIVE_SELECTION, TfIntegratableCandidateListSelectionStyle,
};
use windows::core::{BSTR, GUID, HRESULT, Interface, Result as WinResult, implement};

// DOCUMENTMGR | COUNT | SELECTION | STRING | PAGEINDEX | CURRENTPAGE
const ALL_UPDATE_FLAGS: u32 = 0x3f;
const E_INVALIDARG: HRESULT = HRESULT(0x80070057u32 as i32);
const E_UNEXPECTED: HRESULT = HRESULT(0x8000ffffu32 as i32);

/// {5CE0B8D3-7F6A-4F2E-9A64-1B0E3C7D82A1}
const CANDIDATE_LIST_GUID: GUID = GUID::from_u128(0x5ce0b8d3_7f6a_4f2e_9a64_1b0e3c7d82a1);

#[derive(Default)]
struct CandidateModel {
    visible: bool,
    count: u32,
    selection: u32,
    strings: Vec<String>,
    pages: Vec<u32>,
    current_page: u32,
    /// Set only when the host itself changes selection (for example a native
    /// candidate click). EndUIElement clears it before calling into TSF so a
    /// presentation teardown can never commit a second time.
    host_chosen: Option<u32>,
    ending: bool,
}

#[implement(
    ITfCandidateListUIElementBehavior,
    ITfIntegratableCandidateListUIElement
)]
struct CandidateElement {
    model: Rc<RefCell<CandidateModel>>,
    inner: Weak<RefCell<Inner>>,
    thread_mgr: ITfThreadMgr,
    paths: AppPaths,
}

impl ITfIntegratableCandidateListUIElement_Impl for CandidateElement_Impl {
    fn SetIntegrationStyle(&self, _guidintegrationstyle: &GUID) -> WinResult<()> {
        Ok(())
    }

    fn GetSelectionStyle(&self) -> WinResult<TfIntegratableCandidateListSelectionStyle> {
        Ok(STYLE_ACTIVE_SELECTION)
    }

    fn OnKeyDown(&self, _wparam: WPARAM, _lparam: LPARAM) -> WinResult<BOOL> {
        // Rime's key sink owns candidate navigation and commit. Tell an
        // integrating host not to treat the same key as a search suggestion.
        Ok(BOOL(1))
    }

    fn ShowCandidateNumbers(&self) -> WinResult<BOOL> {
        Ok(BOOL(1))
    }

    fn FinalizeExactCompositionString(&self) -> WinResult<()> {
        Err(windows::core::Error::from(HRESULT(0x80004001u32 as i32)))
    }
}

impl CandidateElement {
    fn diag(&self, message: &str) {
        log_line(
            &self.paths,
            &format!("native candidate UI pid={}: {message}", std::process::id()),
        );
    }
}

impl ITfUIElement_Impl for CandidateElement_Impl {
    fn GetDescription(&self) -> WinResult<BSTR> {
        Ok(BSTR::from("Imee candidate list"))
    }

    fn GetGUID(&self) -> WinResult<GUID> {
        Ok(CANDIDATE_LIST_GUID)
    }

    fn Show(&self, bshow: BOOL) -> WinResult<()> {
        if let Ok(mut model) = self.model.try_borrow_mut() {
            model.visible = bshow.as_bool();
        }
        Ok(())
    }

    fn IsShown(&self) -> WinResult<BOOL> {
        Ok(BOOL(
            self.model
                .try_borrow()
                .map(|model| model.visible as i32)
                .unwrap_or(0),
        ))
    }
}

impl ITfCandidateListUIElement_Impl for CandidateElement_Impl {
    fn GetUpdatedFlags(&self) -> WinResult<u32> {
        Ok(ALL_UPDATE_FLAGS)
    }

    fn GetDocumentMgr(&self) -> WinResult<windows::Win32::UI::TextServices::ITfDocumentMgr> {
        // Do not borrow `Inner`: the host may query this synchronously from
        // UpdateUIElement while TSF owns its mutable borrow.
        unsafe { self.thread_mgr.GetFocus() }.map_err(windows::core::Error::from)
    }

    fn GetCount(&self) -> WinResult<u32> {
        Ok(self
            .model
            .try_borrow()
            .map(|model| model.count)
            .unwrap_or(0))
    }

    fn GetSelection(&self) -> WinResult<u32> {
        Ok(self
            .model
            .try_borrow()
            .map(|model| model.selection)
            .unwrap_or(0))
    }

    fn GetString(&self, uindex: u32) -> WinResult<BSTR> {
        let model = self
            .model
            .try_borrow()
            .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
        let text = model
            .strings
            .get(uindex as usize)
            .ok_or(windows::core::Error::from(E_INVALIDARG))?;
        Ok(BSTR::from(text.as_str()))
    }

    fn GetPageIndex(&self, pindex: *mut u32, usize: u32, pupagecnt: *mut u32) -> WinResult<()> {
        if pupagecnt.is_null() {
            return Err(windows::core::Error::from(E_INVALIDARG));
        }
        let model = self
            .model
            .try_borrow()
            .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
        let pages = &model.pages;
        unsafe {
            pupagecnt.write(pages.len() as u32);
            if !pindex.is_null() {
                if usize < pages.len() as u32 {
                    return Err(windows::core::Error::from(E_INVALIDARG));
                }
                std::ptr::copy_nonoverlapping(pages.as_ptr(), pindex, pages.len());
            }
        }
        Ok(())
    }

    fn SetPageIndex(&self, pindex: *const u32, upagecnt: u32) -> WinResult<()> {
        if pindex.is_null() || upagecnt == 0 {
            return Err(windows::core::Error::from(E_INVALIDARG));
        }
        Ok(())
    }

    fn GetCurrentPage(&self) -> WinResult<u32> {
        Ok(self
            .model
            .try_borrow()
            .map(|model| model.current_page)
            .unwrap_or(0))
    }
}

impl ITfCandidateListUIElementBehavior_Impl for CandidateElement_Impl {
    fn SetSelection(&self, nindex: u32) -> WinResult<()> {
        if let Ok(mut model) = self.model.try_borrow_mut() {
            if nindex >= model.count {
                return Err(windows::core::Error::from(E_INVALIDARG));
            }
            model.selection = nindex;
            model.host_chosen = Some(nindex);
        }
        self.diag(&format!("host SetSelection({nindex})"));
        Ok(())
    }

    fn Finalize(&self) -> WinResult<()> {
        if self
            .model
            .try_borrow()
            .map(|model| model.ending)
            .unwrap_or(true)
        {
            return Ok(());
        }
        let chosen = self
            .model
            .try_borrow_mut()
            .ok()
            .and_then(|mut model| model.host_chosen.take());
        self.diag(&format!("host Finalize chosen={chosen:?}"));
        if let (Some(index), Some(rc)) = (chosen, self.inner.upgrade()) {
            if let Ok(mut inner) = rc.try_borrow_mut() {
                inner.select_native_candidate(index as usize);
            }
        }
        Ok(())
    }

    fn Abort(&self) -> WinResult<()> {
        if self
            .model
            .try_borrow()
            .map(|model| model.ending)
            .unwrap_or(true)
        {
            return Ok(());
        }
        self.diag("host Abort");
        if let Some(rc) = self.inner.upgrade() {
            if let Ok(mut inner) = rc.try_borrow_mut() {
                inner.cancel_composition();
            }
        }
        Ok(())
    }
}

/// One TIP activation's native candidate publication. All calls happen on the
/// TSF apartment thread. The model is shared with the COM element but never
/// borrows `Inner`; host callbacks can query it without re-entrant panics.
pub(crate) struct NativeUi {
    model: Rc<RefCell<CandidateModel>>,
    itf_element: ITfUIElement,
    thread_mgr: ITfThreadMgr,
    ui_id: Option<u32>,
    /// False means the host explicitly asked the text service to draw its own
    /// UI (normal desktop hosts). True means the host renders this element in
    /// its own secure composition band.
    host_rendered: bool,
    paths: AppPaths,
}

impl NativeUi {
    pub(crate) fn new(
        inner: Weak<RefCell<Inner>>,
        thread_mgr: ITfThreadMgr,
        paths: &AppPaths,
    ) -> Self {
        let model = Rc::new(RefCell::new(CandidateModel::default()));
        let object: ITfCandidateListUIElementBehavior = CandidateElement {
            model: Rc::clone(&model),
            inner: inner.clone(),
            thread_mgr: thread_mgr.clone(),
            paths: paths.clone(),
        }
        .into();
        let itf_element: ITfUIElement = object
            .cast()
            .expect("candidate element exposes ITfUIElement");
        Self {
            model,
            itf_element,
            thread_mgr,
            ui_id: None,
            host_rendered: false,
            paths: paths.clone(),
        }
    }

    pub(crate) fn host_rendered(&self) -> bool {
        self.host_rendered && self.ui_id.is_some()
    }

    fn diag(&self, message: &str) {
        log_line(
            &self.paths,
            &format!("native candidate UI pid={}: {message}", std::process::id()),
        );
    }

    /// Publish one real Rime candidate page. The host may synchronously query
    /// the element during UpdateUIElement, so finish updating the model first.
    pub(crate) fn update(&mut self, snapshot: &EngineSnapshot) -> WinResult<()> {
        let inner = snapshot
            .menu
            .as_ref()
            .map(|menu| {
                let candidates: Vec<String> = menu
                    .candidates
                    .iter()
                    .map(|candidate| candidate.text.clone())
                    .collect();
                let count = candidates.len() as u32;
                let selection = (menu.highlighted as u32).min(count.saturating_sub(1));
                (candidates, count, selection)
            })
            .unwrap_or_default();
        {
            let mut model = self
                .model
                .try_borrow_mut()
                .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
            model.strings = inner.0;
            model.count = inner.1;
            model.selection = inner.2;
            model.pages = if model.count == 0 {
                Vec::new()
            } else {
                vec![0]
            };
            model.current_page = 0;
            model.visible = model.count > 0;
            model.host_chosen = None;
            model.ending = false;
        }
        let manager: ITfUIElementMgr =
            self.thread_mgr.cast().map_err(windows::core::Error::from)?;
        if self.ui_id.is_none() {
            let mut show_own_ui = BOOL(1);
            let mut id = 0u32;
            unsafe { manager.BeginUIElement(&self.itf_element, &mut show_own_ui, &mut id) }
                .map_err(windows::core::Error::from)?;
            self.ui_id = Some(id);
            // TSF contract: FALSE asks the text service not to draw its own
            // window because the host owns presentation for this element.
            self.host_rendered = !show_own_ui.as_bool();
            self.diag(&format!(
                "BeginUIElement id={id} allowExternal={} hostRendered={} count={}",
                show_own_ui.as_bool(),
                self.host_rendered,
                self.model.borrow().count
            ));
        }
        if let Some(id) = self.ui_id {
            unsafe { manager.UpdateUIElement(id) }.map_err(windows::core::Error::from)?;
        }
        Ok(())
    }

    pub(crate) fn end(&mut self) {
        let Some(id) = self.ui_id.take() else {
            return;
        };
        // Teardown is not a mouse choice. Clear this before EndUIElement,
        // which may synchronously call Finalize on some TSF implementations.
        if let Ok(mut model) = self.model.try_borrow_mut() {
            model.host_chosen = None;
            model.visible = false;
            model.ending = true;
        }
        let manager = self.thread_mgr.cast::<ITfUIElementMgr>().ok();
        let result = manager.map(|manager| unsafe { manager.EndUIElement(id) });
        self.diag(&format!("EndUIElement id={id} result={result:?}"));
        if let Ok(mut model) = self.model.try_borrow_mut() {
            model.ending = false;
        }
        self.host_rendered = false;
    }
}
