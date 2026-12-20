//! Read-only UI Automation adapter for explicitly selected text. It never
//! reads password fields (UIA marks them protected) and never edits content.

pub fn read_selection() -> Option<String> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        };
        use windows::Win32::UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
        };
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let focused = automation.GetFocusedElement().ok()?;
        let pattern: IUIAutomationTextPattern =
            focused.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pattern.GetSelection().ok()?;
        if ranges.Length().ok()? <= 0 {
            return None;
        }
        let range = ranges.GetElement(0).ok()?;
        let text = range.GetText(-1).ok()?.to_string();
        let text = text.trim_matches('\0').to_string();
        if text.trim().is_empty() {
            None
        } else {
            Some(text.chars().take(24_000).collect())
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}
