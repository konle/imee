//! Shared building blocks for Imee: a personal Windows input method developed
//! on librime, with optional support for third-party Rime lexicons.

pub mod ai;
pub mod ai_health;
pub mod anchor;
pub mod appearance;
pub mod background;
#[cfg(windows)]
pub mod brand_icon;
pub mod catalog;
pub mod client;
pub mod config;
#[cfg(windows)]
pub mod context_menu;
pub mod deploy;
pub mod engine;
pub mod error;
pub mod fonts;
pub mod github_auth;
pub mod instance;
pub mod ipc;
pub mod menu_hotkey;
#[cfg(windows)]
pub mod native_sink;
pub mod options;
pub mod protocol;
pub mod render_protocol;
pub mod rime;
pub mod runtime;
mod secrets;
pub mod text_commit;
#[cfg(windows)]
pub mod tsf_install;
pub mod tsf_port;
pub mod upstream;
pub mod voice;
pub mod voice_local;
pub mod voice_service;
pub mod workspace;

pub use error::{ImeeError, Result};

/// Product identity shared by the engine, TSF text service and settings app.
pub const PRODUCT: &str = "Imee";
/// Product label for user-facing headings. It names Imee and its intended use,
/// never a third-party lexicon or its author.
pub const PRODUCT_LABEL: &str = "Imee · 个人自用输入法";
/// Neutral display name registered with Windows and shown in tray/status UI.
pub const IME_NAME: &str = "Imee 输入法";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stable identifiers used by the per-user TSF installation.
pub const TSF_CLSID: &str = "{8E4B1F3A-2D76-4C9B-A7E1-5F0C3D8B6A21}";
pub const TSF_PROFILE_GUID: &str = "{D1C6B52E-9C4A-4D77-8F0D-9C4E7A2B1F63}";
pub const TSF_LANGID: u16 = 0x0804;

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn product_names_do_not_borrow_a_third_party_lexicon_brand() {
        assert_eq!(PRODUCT, "Imee");
        assert_eq!(PRODUCT_LABEL, "Imee · 个人自用输入法");
        assert_eq!(IME_NAME, "Imee 输入法");
        for third_party in ["万象", "Wanxiang", "Weasel", "Rime"] {
            assert!(!PRODUCT_LABEL.contains(third_party));
            assert!(!IME_NAME.contains(third_party));
        }
    }
}
