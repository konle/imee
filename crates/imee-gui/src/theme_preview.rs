//! Settings-owned native candidate preview.
//!
//! The GUI never paints this preview. It launches the normal `imee-ui-host`
//! renderer as an isolated child and sends ephemeral draft frames through the
//! additive `HostCommand::Preview` path. In the host those frames enter the
//! same appearance resolution, layout and GDI paint path as real candidates;
//! only their physical screen placement is dock-relative.

use imee_core::appearance::RuntimeAppearance;
use imee_core::config::AppPaths;
use imee_core::protocol::{CandidateInfo, CompositionInfo, EngineSnapshot, EngineStatus, MenuPage};
use imee_core::render_protocol::{HostCommand, RENDER_PROTOCOL, RenderState, UiRect};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};

// Logical Rune points shared with the rail renderer. The Win32 geometry query
// converts them to physical pixels with the settings window's DPI.
pub(crate) const PREVIEW_RAIL_WIDTH: f32 = 460.0;
pub(crate) const PREVIEW_DOCK_LEFT: f32 = 16.0;
pub(crate) const PREVIEW_DOCK_TOP: f32 = 46.0;
pub(crate) const PREVIEW_DOCK_WIDTH: f32 = 428.0;
pub(crate) const PREVIEW_DOCK_HEIGHT: f32 = 250.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ThemePreviewState {
    #[default]
    Idle,
    Running,
    Unavailable,
}

pub(crate) struct ThemePreview {
    pub(crate) state: ThemePreviewState,
    pub(crate) message: String,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    last_frame: Option<String>,
    retry_blocked: bool,
}

impl Default for ThemePreview {
    fn default() -> Self {
        Self {
            state: ThemePreviewState::Idle,
            message: String::new(),
            child: None,
            stdin: None,
            last_frame: None,
            retry_blocked: false,
        }
    }
}

impl Drop for ThemePreview {
    fn drop(&mut self) {
        self.stop();
    }
}

impl ThemePreview {
    fn transition(&mut self, state: ThemePreviewState, message: impl Into<String>) -> bool {
        let changed = self.state != state;
        self.state = state;
        self.message = message.into();
        changed
    }

    fn stop(&mut self) -> bool {
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.last_frame = None;
        self.retry_blocked = false;
        self.transition(ThemePreviewState::Idle, "")
    }

    fn unavailable(&mut self, reason: impl Into<String>) -> bool {
        let reason = reason.into();
        self.stdin.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.last_frame = None;
        self.retry_blocked = true;
        self.transition(
            ThemePreviewState::Unavailable,
            format!("真实预览暂不可用：{reason}"),
        )
    }

    fn preview_exe() -> Option<PathBuf> {
        let sibling = std::env::current_exe()
            .ok()?
            .parent()?
            .join(if cfg!(windows) {
                "imee-ui-host.exe"
            } else {
                "imee-ui-host"
            });
        sibling.is_file().then_some(sibling)
    }

    fn spawn(&mut self, paths: &AppPaths) -> Result<(), String> {
        let exe = Self::preview_exe()
            .ok_or_else(|| "找不到与设置程序同目录的 imee-ui-host.exe".to_string())?;
        let mut command = Command::new(&exe);
        command
            .arg("--home")
            .arg(&paths.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .spawn()
            .map_err(|error| format!("无法启动 {}：{error}", exe.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法建立预览输入通道".to_string())?;
        self.child = Some(child);
        self.stdin = Some(stdin);
        Ok(())
    }

    fn send_line(&mut self, line: &str) -> Result<(), String> {
        if let Some(child) = self.child.as_mut()
            && let Ok(Some(status)) = child.try_wait()
        {
            return Err(format!("原生预览进程已退出（{status}）"));
        }
        let stdin = self.stdin.as_mut().ok_or("预览输入通道未连接")?;
        writeln!(stdin, "{line}")
            .and_then(|_| stdin.flush())
            .map_err(|error| format!("无法发送预览帧：{error}"))
    }

    /// Synchronize the single preview child with the current editor state.
    /// Returns true when visible status text changed. Draft colors enter only
    /// through `appearance`; this function never writes settings or broadcasts
    /// a settings revision.
    pub(crate) fn sync(
        &mut self,
        active: bool,
        paths: &AppPaths,
        appearance: &RuntimeAppearance,
        snapshot: &EngineSnapshot,
    ) -> bool {
        if !active {
            return self.stop();
        }
        let Some(context) = preview_context() else {
            if self.state == ThemePreviewState::Unavailable {
                return false;
            }
            return self.unavailable("无法定位 Imee 设置窗口所在的显示器");
        };
        if self.child.is_none() {
            if self.retry_blocked {
                return false;
            }
            if let Err(error) = self.spawn(paths) {
                return self.unavailable(error);
            }
        }
        if !context.foreground {
            let hidden = r#"{"op":"hide_candidate"}"#;
            if self.last_frame.as_deref() == Some(hidden) {
                return false;
            }
            return match self.send_line(hidden) {
                Ok(()) => {
                    self.last_frame = Some(hidden.into());
                    false
                }
                Err(error) => self.unavailable(error),
            };
        }
        let dock = context.dock;
        let mut render = RenderState {
            snapshot: snapshot.clone(),
            menu: None,
            menu_selected: 0,
            scale: appearance.candidate_scale,
            show_comments: appearance.show_comments,
            palette: appearance.palette.clone(),
            caret: Some(dock),
            caret_evidence: None,
            candidate_font: appearance.candidate_font.clone(),
            candidate_font_path: appearance.candidate_font_path.clone(),
            appearance_owner: 1,
            presenter: false,
            protocol: RENDER_PROTOCOL,
        };
        render.caret = Some(UiRect {
            left: dock.left,
            top: dock.top,
            right: dock.left,
            bottom: dock.top,
        });
        let frame = HostCommand::Preview {
            render: Box::new(render),
            appearance: Box::new(appearance.clone()),
            dock,
        };
        let line = match serde_json::to_string(&frame) {
            Ok(line) => line,
            Err(error) => return self.unavailable(format!("无法编码预览草稿：{error}")),
        };
        if self.last_frame.as_deref() == Some(line.as_str()) {
            return false;
        }
        match self.send_line(&line) {
            Ok(()) => {
                self.last_frame = Some(line);
                self.transition(
                    ThemePreviewState::Running,
                    "原生实时预览运行中 · 拖动调色或修改主题会立即重绘。",
                )
            }
            Err(error) => self.unavailable(error),
        }
    }
}

/// Neutral representative content for the native preview. It intentionally
/// does not start Rime or read the user's lexicon: every color role needed by
/// the candidate window is exercised deterministically.
pub(crate) fn sample_snapshot() -> EngineSnapshot {
    EngineSnapshot {
        status: EngineStatus {
            schema_id: "imee-theme-preview".into(),
            schema_name: "Imee".into(),
            composing: true,
            ..EngineStatus::default()
        },
        composition: Some(CompositionInfo {
            preedit: "ni hao".into(),
            cursor_pos: 6,
            sel_start: 3,
            sel_end: 6,
        }),
        menu: Some(MenuPage {
            page_size: 4,
            page_no: 0,
            is_last_page: false,
            highlighted: 0,
            candidates: vec![
                CandidateInfo {
                    text: "你好".into(),
                    comment: "ni hao".into(),
                    label: "1.".into(),
                },
                CandidateInfo {
                    text: "你好吗".into(),
                    comment: "ma".into(),
                    label: "2.".into(),
                },
                CandidateInfo {
                    text: "输入法".into(),
                    comment: "ru fu fa".into(),
                    label: "3.".into(),
                },
                CandidateInfo {
                    text: "词库".into(),
                    comment: "ci ku".into(),
                    label: "4.".into(),
                },
            ],
        }),
        engine_ready: true,
        ..EngineSnapshot::default()
    }
}

struct PreviewContext {
    dock: UiRect,
    foreground: bool,
}

#[cfg(windows)]
fn preview_context() -> Option<PreviewContext> {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetForegroundWindow, IsIconic, IsWindowVisible,
    };
    let wide: Vec<u16> = imee_core::IME_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hwnd = unsafe {
        windows::Win32::UI::WindowsAndMessaging::FindWindowW(
            None,
            windows::core::PCWSTR(wide.as_ptr()),
        )
    }
    .ok()?;
    if hwnd.0.is_null() {
        return None;
    }
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) }.ok()?;
    let mut origin = POINT { x: 0, y: 0 };
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let scale = dpi / 96.0;
    let right = origin.x + client.right;
    let left = right as f32 - PREVIEW_RAIL_WIDTH * scale + PREVIEW_DOCK_LEFT * scale;
    let top = origin.y as f32 + PREVIEW_DOCK_TOP * scale;
    let dock = UiRect {
        left: left.round() as i32,
        top: top.round() as i32,
        right: (left + PREVIEW_DOCK_WIDTH * scale).round() as i32,
        bottom: (top + PREVIEW_DOCK_HEIGHT * scale).round() as i32,
    };
    let foreground = visible && unsafe { GetForegroundWindow() } == hwnd;
    Some(PreviewContext { dock, foreground })
}

#[cfg(not(windows))]
fn preview_context() -> Option<PreviewContext> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_preview_sample_covers_selected_unselected_preedit_and_pages() {
        let sample = sample_snapshot();
        assert!(sample.engine_ready);
        let composition = sample.composition.expect("preedit");
        assert_eq!(
            &composition.preedit[composition.sel_start..composition.sel_end],
            "hao"
        );
        let menu = sample.menu.expect("candidates");
        assert_eq!(menu.highlighted, 0);
        assert_eq!(menu.candidates.len(), 4);
        assert!(!menu.is_last_page);
        assert!(menu.candidates[0].text == "你好" && menu.candidates[0].comment == "ni hao");
    }
}
