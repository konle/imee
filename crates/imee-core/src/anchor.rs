//! Out-of-process candidate anchor policy.
//!
//! TSF supplies raw text-caret observations; this module runs in the
//! hot-swappable UI renderer. Keeping validation, caching and fallback here
//! means a future multi-monitor or host-specific positioning fix does not
//! require replacing the DLL loaded in every application.

use crate::render_protocol::{CaretEvidence, UiRect};
use std::time::{Duration, Instant};

/// A missing synchronous extent is normally transient within one composition.
/// Do not let a cached caret outlive its usefulness and pin the popup.
pub const CARET_CACHE_TTL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorSource {
    /// Current caret rectangle reported by TSF `GetTextExt`.
    Observed,
    /// Last plausible observation in the same focus context; editing surfaces
    /// sometimes omit a synchronous extent while composition is still alive.
    Cached,
    /// Effective legacy field sent by pre-v0.9 shims.
    Legacy,
    /// Mouse fallback is allowed only when Windows gives no usable foreground
    /// window rectangle at all.
    Pointer,
    /// No reliable caret and no trustworthy mouse anchor. Stay inside the
    /// foreground application rather than jumping to another monitor.
    ForegroundFallback,
    /// No evidence available: deterministic safe origin.
    Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnchorDecision {
    /// Effective caret-like rectangle. The popup is anchored at
    /// `(rect.left, rect.bottom)` just as it was with the legacy rect.
    pub rect: UiRect,
    pub source: AnchorSource,
}

fn plausible(rect: &UiRect) -> bool {
    // A caret is a thin vertical rectangle. Some TSF hosts legitimately report
    // a zero-width insertion extent, so only reject inverted/zero-height or
    // empty rectangles.
    rect.right >= rect.left
        && rect.bottom > rect.top
        && rect.left > -32_768
        && rect.top > -32_768
        && rect.right < 65_536
        && rect.bottom < 65_536
        && rect.right - rect.left <= 16_384
        && rect.bottom - rect.top <= 16_384
}

fn valid_window(rect: &UiRect) -> bool {
    rect.right > rect.left
        && rect.bottom > rect.top
        && rect.left >= -32_768
        && rect.top >= -32_768
        && rect.right <= 65_535
        && rect.bottom <= 65_535
}

fn point(x: i32, y: i32) -> UiRect {
    UiRect {
        left: x,
        top: y,
        right: x,
        bottom: y,
    }
}

/// Per-renderer-session memory. The TSF shim only reports raw facts; deciding
/// whether an observation is usable and remembering the last good one happens
/// entirely in the disposable renderer process.
#[derive(Debug)]
pub struct AnchorPolicy {
    context: u64,
    cached: Option<UiRect>,
    cached_at: Option<Instant>,
    has_context: bool,
}

impl Default for AnchorPolicy {
    fn default() -> Self {
        Self {
            context: 0,
            cached: None,
            cached_at: None,
            has_context: false,
        }
    }
}

impl AnchorPolicy {
    /// Select an anchor from raw evidence.
    ///
    /// `legacy` is used only when an older shim did not send `CaretEvidence`.
    /// For v0.9 shims the mouse location is intentionally *not* used while a
    /// real foreground window exists. A stale mouse on a second monitor was
    /// the cause of Terminal candidates abandoning the caret; a window-local
    /// fallback keeps the popup attached to the application even when its
    /// custom text engine cannot provide `GetTextExt`.
    pub fn choose(
        &mut self,
        evidence: Option<&CaretEvidence>,
        legacy: Option<UiRect>,
        pointer: Option<UiPoint>,
        foreground: Option<UiRect>,
    ) -> AnchorDecision {
        self.choose_at(evidence, legacy, pointer, foreground, Instant::now())
    }

    fn choose_at(
        &mut self,
        evidence: Option<&CaretEvidence>,
        legacy: Option<UiRect>,
        pointer: Option<UiPoint>,
        foreground: Option<UiRect>,
        now: Instant,
    ) -> AnchorDecision {
        if let Some(evidence) = evidence {
            // Context identity is tracked externally. A new focus never
            // inherits the previous application's last caret.
            if !self.has_context || self.context != evidence.context {
                self.context = evidence.context;
                self.has_context = true;
                self.cached = None;
                self.cached_at = None;
            }
            if let Some(rect) = evidence.observed.filter(plausible) {
                self.cached = Some(rect);
                self.cached_at = Some(now);
                return AnchorDecision {
                    rect,
                    source: AnchorSource::Observed,
                };
            }
            if let Some(rect) = self.cached.filter(|_| {
                self.cached_at
                    .is_some_and(|at| now.saturating_duration_since(at) <= CARET_CACHE_TTL)
            }) {
                return AnchorDecision {
                    rect,
                    source: AnchorSource::Cached,
                };
            }
        } else if let Some(rect) = legacy.filter(plausible) {
            return AnchorDecision {
                rect,
                source: AnchorSource::Legacy,
            };
        }

        if let Some(window) = foreground.filter(valid_window) {
            let width = window.right - window.left;
            let height = window.bottom - window.top;
            // Conservative lower-left text-origin estimate inside the focused
            // window. A small fraction keeps compact dialogs and maximized
            // terminals on their own monitor.
            let x = window.left + (width / 16).clamp(12, 320);
            let y = window.bottom - (height / 24).clamp(12, 160);
            return AnchorDecision {
                rect: point(x, y),
                source: AnchorSource::ForegroundFallback,
            };
        }

        if let Some(pointer) = pointer {
            return AnchorDecision {
                rect: point(pointer.x, pointer.y),
                source: AnchorSource::Pointer,
            };
        }

        AnchorDecision {
            rect: UiRect::default(),
            source: AnchorSource::Origin,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> UiRect {
        UiRect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn evidence(rect: Option<UiRect>, context: u64) -> CaretEvidence {
        CaretEvidence {
            observed: rect,
            clipped: false,
            context,
        }
    }

    #[test]
    fn live_tsf_observation_wins_over_cache_and_pointer() {
        let mut policy = AnchorPolicy::default();
        let decision = policy.choose(
            Some(&evidence(Some(rect(320, 1800, 323, 1832)), 1)),
            Some(rect(10, 10, 12, 30)),
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(decision.source, AnchorSource::Observed);
        assert_eq!((decision.rect.left, decision.rect.bottom), (320, 1832));
    }

    #[test]
    fn renderer_cache_survives_transient_missing_extent_in_same_context() {
        let mut policy = AnchorPolicy::default();
        let first = policy.choose(
            Some(&evidence(Some(rect(320, 1800, 323, 1832)), 7)),
            None,
            None,
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(first.source, AnchorSource::Observed);
        let second = policy.choose(
            Some(&evidence(None, 7)),
            None,
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(second.source, AnchorSource::Cached);
        assert_eq!((second.rect.left, second.rect.bottom), (320, 1832));
    }

    #[test]
    fn new_focus_context_never_reuses_previous_application_cache() {
        let mut policy = AnchorPolicy::default();
        let _ = policy.choose(
            Some(&evidence(Some(rect(320, 1800, 323, 1832)), 7)),
            None,
            None,
            Some(rect(0, 0, 3840, 2088)),
        );
        let next = policy.choose(
            Some(&evidence(None, 8)),
            Some(rect(5000, 1900, 5003, 1930)), // ignored even if legacy carries stale data
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(next.source, AnchorSource::ForegroundFallback);
        assert_eq!((next.rect.left, next.rect.bottom), (240, 2001));
    }

    #[test]
    fn renderer_cache_expires_and_never_pins_a_stale_multi_monitor_anchor() {
        let start = Instant::now();
        let mut policy = AnchorPolicy::default();
        let first = policy.choose_at(
            Some(&evidence(Some(rect(320, 1800, 323, 1832)), 7)),
            None,
            None,
            Some(rect(0, 0, 3840, 2088)),
            start,
        );
        assert_eq!(first.source, AnchorSource::Observed);
        let still_fresh = policy.choose_at(
            Some(&evidence(None, 7)),
            None,
            None,
            Some(rect(0, 0, 3840, 2088)),
            start + CARET_CACHE_TTL,
        );
        assert_eq!(still_fresh.source, AnchorSource::Cached);
        let expired = policy.choose_at(
            Some(&evidence(None, 7)),
            None,
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(0, 0, 3840, 2088)),
            start + CARET_CACHE_TTL + Duration::from_millis(1),
        );
        assert_eq!(expired.source, AnchorSource::ForegroundFallback);
        assert!((0..3840).contains(&expired.rect.left));
    }

    #[test]
    fn terminal_without_extent_never_falls_back_to_mouse_on_second_monitor() {
        let mut policy = AnchorPolicy::default();
        let decision = policy.choose(
            Some(&evidence(None, 1)),
            Some(rect(5000, 1900, 5000, 1900)),
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(decision.source, AnchorSource::ForegroundFallback);
        assert_eq!((decision.rect.left, decision.rect.bottom), (240, 2001));
        assert!(decision.rect.left >= 0 && decision.rect.left < 3840);
        assert!(decision.rect.bottom >= 0 && decision.rect.bottom <= 2088);
    }

    #[test]
    fn zero_or_inverted_observation_is_rejected_and_does_not_poison_cache() {
        let mut policy = AnchorPolicy::default();
        for bad in [
            rect(0, 0, 0, 0),
            rect(12, 12, 0, 30),
            rect(-40_000, 0, 10, 10),
        ] {
            let decision = policy.choose(
                Some(&evidence(Some(bad), 1)),
                None,
                Some(UiPoint { x: 10, y: 10 }),
                Some(rect(0, 0, 3840, 2088)),
            );
            assert_eq!(decision.source, AnchorSource::ForegroundFallback);
        }
    }

    #[test]
    fn zero_width_insertion_caret_is_valid_observed_evidence() {
        let mut policy = AnchorPolicy::default();
        let caret = rect(742, 180, 742, 212);
        let decision = policy.choose(
            Some(&evidence(Some(caret), 1)),
            None,
            Some(UiPoint { x: 100, y: 100 }),
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(decision.source, AnchorSource::Observed);
        assert_eq!(decision.rect, caret);
        assert_eq!((decision.rect.left, decision.rect.bottom), (742, 212));
    }

    #[test]
    fn small_window_fallback_stays_inside_window() {
        let mut policy = AnchorPolicy::default();
        let decision = policy.choose(
            Some(&evidence(None, 1)),
            None,
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(100, 200, 900, 800)),
        );
        assert_eq!(decision.source, AnchorSource::ForegroundFallback);
        assert!(decision.rect.left > 100 && decision.rect.left < 900);
        assert!(decision.rect.bottom > 200 && decision.rect.bottom < 800);
    }

    #[test]
    fn legacy_shim_keeps_frozen_compatibility_behavior() {
        let mut policy = AnchorPolicy::default();
        let legacy = rect(500, 900, 502, 924);
        let decision = policy.choose(
            None,
            Some(legacy),
            Some(UiPoint { x: 5000, y: 1900 }),
            Some(rect(0, 0, 3840, 2088)),
        );
        assert_eq!(decision.source, AnchorSource::Legacy);
        assert_eq!(decision.rect, legacy);
    }

    #[test]
    fn pointer_only_when_no_window_or_text_evidence_exists() {
        let mut policy = AnchorPolicy::default();
        let pointer = UiPoint { x: 1400, y: 900 };
        let decision = policy.choose(Some(&evidence(None, 1)), None, Some(pointer), None);
        assert_eq!(decision.source, AnchorSource::Pointer);
        assert_eq!((decision.rect.left, decision.rect.bottom), (1400, 900));
        let origin = policy.choose(Some(&evidence(None, 1)), None, None, None);
        assert_eq!(origin.source, AnchorSource::Origin);
    }

    #[test]
    fn evidence_is_wire_compatible_and_unknown_fields_are_ignored() {
        let json = r#"{"observed":{"left":320,"top":1800,"right":323,"bottom":1832},"clipped":false,"context":9,"future":7}"#;
        let decoded: CaretEvidence = serde_json::from_str(json).unwrap();
        assert_eq!(decoded.observed.unwrap().bottom, 1832);
        assert_eq!(decoded.context, 9);
    }
}
