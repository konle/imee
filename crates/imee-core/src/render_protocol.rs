//! Versioned JSON-line protocol between the stable TSF shim and the disposable
//! out-of-process candidate-window host. Both sides ignore unknown fields so
//! the host can be upgraded without unloading the DLL from any application.

use crate::protocol::{EngineSnapshot, MenuModel};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct UiRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RenderState {
    pub snapshot: EngineSnapshot,
    pub menu: Option<MenuModel>,
    pub menu_selected: usize,
    pub scale: f32,
    pub show_comments: bool,
    pub palette: String,
    /// Caret rectangle in physical screen coordinates, or None to use cursor.
    pub caret: Option<UiRect>,
    #[serde(default)]
    pub candidate_font: Option<String>,
    #[serde(default)]
    pub candidate_font_path: Option<String>,
    /// New renderers own appearance and reload the global settings snapshot
    /// themselves. Zero means an older shim; the typed fields below are then
    /// only a fallback. This additive marker lets future renderers identify
    /// host-owned peers without requiring the shim to know new fields.
    #[serde(default)]
    pub appearance_owner: u32,
    pub protocol: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostCommand {
    Render(RenderState),
    HideCandidate,
    HideMenu,
    ContextMenu { model: MenuModel },
    Shutdown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MenuHitMsg {
    Schema { index: usize },
    SwitchRow { index: usize },
    ActiveSwitch { index: usize },
    SetSwitch { index: usize, state: usize },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum HostEvent {
    CandidateClick {
        index: usize,
    },
    CandidateContext,
    MenuClick {
        hit: MenuHitMsg,
    },
    MenuClose,
    ContextCommand {
        command: u32,
    },
    HostUnavailable {
        reason: String,
    },
    /// Injected into the shim's event receiver by the local dictation worker.
    VoiceText {
        text: String,
    },
    VoiceError {
        message: String,
    },
}

/// Protocol version is deliberately additive: both sides ignore unknown JSON
/// fields. A shim validates this number before sending a state to a host.
pub const RENDER_PROTOCOL: u32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_protocol_round_trips_semantic_events_and_ignores_future_fields() {
        let event = HostEvent::MenuClick {
            hit: MenuHitMsg::SetSwitch { index: 7, state: 1 },
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"event\":\"menu_click\""));
        let decoded: HostEvent = serde_json::from_str(&json).unwrap();
        assert!(matches!(
            decoded,
            HostEvent::MenuClick {
                hit: MenuHitMsg::SetSwitch { index: 7, state: 1 }
            }
        ));
        let newer: HostCommand =
            serde_json::from_str(r#"{"op":"shutdown","future":true}"#).unwrap();
        assert!(matches!(newer, HostCommand::Shutdown));
        let ctx: HostEvent =
            serde_json::from_str(r#"{"event":"context_command","command":100,"newField":3}"#)
                .unwrap();
        assert!(matches!(ctx, HostEvent::ContextCommand { command: 100 }));
    }
}
