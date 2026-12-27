//! Versioned JSON-line protocol between the stable TSF shim and the disposable
//! out-of-process candidate-window host. Both sides ignore unknown fields so
//! the host can be upgraded without unloading the DLL from any application.

use crate::appearance::RuntimeAppearance;
use crate::protocol::{EngineSnapshot, MenuModel};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UiRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Raw caret observations from the in-process TSF shim. The shim must not
/// choose between a mouse pointer and a real text caret: that policy belongs
/// to the disposable renderer so positioning fixes ship without replacing a
/// DLL that is already loaded into applications.
///
/// `observed` is the raw result of the current synchronous TSF GetTextExt
/// observation in physical virtual-screen coordinates; it is deliberately not
/// validated or cached here. `context` identifies one focus generation so the
/// renderer can invalidate its own cache when the host changes context.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaretEvidence {
    #[serde(default)]
    pub observed: Option<UiRect>,
    #[serde(default)]
    pub clipped: bool,
    #[serde(default)]
    pub context: u64,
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
    /// Additive v0.9 evidence. Older renderers ignore this field and keep
    /// using the frozen `caret` compatibility field; newer renderers own the
    /// anchor-selection fallback policy.
    #[serde(default)]
    pub caret_evidence: Option<CaretEvidence>,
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
    /// Additive capability request. When true the renderer paints the
    /// candidate frame into shared memory and emits `HostEvent::PresenterFrame`
    /// instead of showing its own desktop window. Older renderers ignore this
    /// field and stay on the existing external-window path.
    #[serde(default)]
    pub presenter: bool,
    pub protocol: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PresenterPointerButton {
    Left,
    Right,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum HostCommand {
    Render(RenderState),
    /// Semantic pointer event from the TSF-owned presenter. Coordinates are
    /// client pixels relative to the presenter frame; the renderer remains
    /// the only owner of candidate hit testing and menu policy.
    PresenterPointer {
        x: i32,
        y: i32,
        button: PresenterPointerButton,
    },
    /// Settings-owned candidate preview. It is never sent by the TSF shim:
    /// the GUI supplies an ephemeral draft appearance, neutral sample snapshot
    /// and a physical-pixel dock rectangle. The renderer feeds it through the
    /// same appearance/apply/layout/paint path as `Render`; only placement is
    /// dock-relative instead of caret-relative. Dropping a draft causes no
    /// settings write or broadcast.
    Preview {
        render: Box<RenderState>,
        appearance: Box<RuntimeAppearance>,
        dock: UiRect,
    },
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
    VoiceError {
        message: String,
    },
    /// Internal loopback event posted by the TSF shim to its own receiver
    /// window after an asynchronous read-only caret edit session completes.
    /// Renderers never emit this variant; unknown variants are ignored by
    /// older helpers, so the additive wire format stays compatible.
    CaretProbeResult {
        request: u64,
        context: u64,
        observed: Option<UiRect>,
        clipped: bool,
        timed_out: bool,
    },
    /// Complete candidate frame ready in the named shared section. The TSF
    /// receiver copies the pixels before handing a displayable frame to its
    /// minimal presenter window.
    PresenterFrame {
        mapping: String,
        slot: u32,
        seq: u64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        radius: i32,
    },
}

/// Protocol envelope version is deliberately additive: both sides ignore
/// unknown JSON fields. The renderer accepts the supported range; additive
/// fields such as `caret_evidence` do not require a version bump.
pub const RENDER_PROTOCOL: u32 = 1;
/// All v1 changes are additive JSON fields. Keep the envelope version at 1 so
/// rolling upgrades remain compatible in both directions.
pub const RENDER_PROTOCOL_MIN: u32 = 1;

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

    fn frame(evidence: Option<CaretEvidence>) -> RenderState {
        RenderState {
            snapshot: EngineSnapshot::default(),
            menu: None,
            menu_selected: 0,
            scale: 1.0,
            show_comments: true,
            palette: "ink".into(),
            caret: Some(UiRect {
                left: 10,
                top: 20,
                right: 12,
                bottom: 44,
            }),
            caret_evidence: evidence,
            candidate_font: None,
            candidate_font_path: None,
            appearance_owner: 2,
            presenter: false,
            protocol: RENDER_PROTOCOL,
        }
    }

    #[test]
    fn legacy_v1_frame_without_evidence_still_deserializes() {
        let mut value = serde_json::to_value(frame(None)).unwrap();
        value.as_object_mut().unwrap().remove("caret_evidence");
        let legacy = serde_json::to_string(&value).unwrap();
        let decoded: RenderState = serde_json::from_str(&legacy).unwrap();
        assert_eq!(decoded.protocol, 1);
        assert!(decoded.caret.is_some());
        assert!(decoded.caret_evidence.is_none());
    }

    #[test]
    fn new_v1_frame_carries_raw_evidence_without_changing_envelope_version() {
        let evidence = CaretEvidence {
            observed: Some(UiRect {
                left: 320,
                top: 1800,
                right: 323,
                bottom: 1832,
            }),
            clipped: true,
            context: 42,
        };
        let wire = serde_json::to_string(&frame(Some(evidence.clone()))).unwrap();
        let value: serde_json::Value = serde_json::from_str(&wire).unwrap();
        assert_eq!(value["protocol"], 1);
        assert_eq!(value["caret_evidence"]["context"], 42);
        #[derive(Deserialize)]
        struct LegacyRendererFrame {
            caret: Option<UiRect>,
            protocol: u32,
        }
        let legacy: LegacyRendererFrame = serde_json::from_str(&wire).unwrap();
        assert_eq!(legacy.protocol, 1);
        assert_eq!(legacy.caret.unwrap().bottom, 44);
        let decoded: RenderState = serde_json::from_str(&wire).unwrap();
        assert_eq!(decoded.caret_evidence, Some(evidence));
        assert_eq!(decoded.caret.unwrap().bottom, 44);
    }

    #[test]
    fn presenter_fields_and_events_are_additive_v1_extensions() {
        let mut value = serde_json::to_value(frame(None)).unwrap();
        value.as_object_mut().unwrap().remove("presenter");
        let legacy: RenderState = serde_json::from_str(&value.to_string()).unwrap();
        assert!(!legacy.presenter);

        let event = HostEvent::PresenterFrame {
            mapping: "Local\\ImeeHostFrame-test".into(),
            slot: 1,
            seq: 9,
            x: 10,
            y: 20,
            width: 300,
            height: 80,
            radius: 11,
        };
        let wire = serde_json::to_string(&event).unwrap();
        assert!(wire.contains("\"event\":\"presenter_frame\""));
        let decoded: HostEvent = serde_json::from_str(&wire).unwrap();
        assert!(matches!(
            decoded,
            HostEvent::PresenterFrame {
                slot: 1,
                seq: 9,
                width: 300,
                height: 80,
                ..
            }
        ));

        let command: HostCommand = serde_json::from_str(
            r#"{"op":"presenter_pointer","x":44,"y":17,"button":"left"}"#,
        )
        .unwrap();
        assert!(matches!(
            command,
            HostCommand::PresenterPointer {
                x: 44,
                y: 17,
                button: PresenterPointerButton::Left
            }
        ));
    }

    #[test]
    fn async_caret_probe_result_is_an_additive_internal_event() {
        let event = HostEvent::CaretProbeResult {
            request: 7,
            context: 11,
            observed: Some(UiRect {
                left: 742,
                top: 180,
                right: 742,
                bottom: 212,
            }),
            clipped: false,
            timed_out: false,
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"event\":\"caret_probe_result\""));
        let decoded: HostEvent = serde_json::from_str(&json).unwrap();
        assert!(matches!(
            decoded,
            HostEvent::CaretProbeResult {
                request: 7,
                observed: Some(UiRect {
                    left: 742,
                    bottom: 212,
                    ..
                }),
                timed_out: false,
                ..
            }
        ));
    }
}
