//! GitHub personal access token validation and per-user DPAPI storage.
//!
//! The token is only ever sent in the `Authorization` header to
//! `https://api.github.com` (never to release-asset hosts, user-supplied URLs,
//! logs, settings files, or process command lines).

use crate::config::AppPaths;
use crate::error::{ImeeError, Result};
use serde::{Deserialize, Serialize};

const TOKEN_SECRET: &str = "github_token.dpapi";
const MAX_TOKEN_CHARS: usize = 256;

/// Authenticated GitHub REST core quota reported by `GET /rate_limit`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubAuthStatus {
    pub authenticated: bool,
    pub limit: u64,
    pub remaining: u64,
    pub reset_unix: u64,
    pub reset_after_seconds: u64,
}

/// Normalize and validate a pasted GitHub personal access token.
///
/// Only classic (`ghp_…`) and fine-grained (`github_pat_…`) PATs are accepted.
/// Restricting the character set also guarantees that the value can never break
/// out of the quoted curl configuration line used to send the auth header.
/// Error messages describe the expected format and never echo the input.
pub fn normalize_pat(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ImeeError::Config(
            "请输入 GitHub 令牌（Personal Access Token）。".into(),
        ));
    }
    if trimmed.len() > MAX_TOKEN_CHARS || !trimmed.is_ascii() {
        return Err(ImeeError::Config(
            "GitHub 令牌格式不正确：仅支持 ghp_ 或 github_pat_ 开头的 ASCII Personal Access Token。"
                .into(),
        ));
    }
    let suffix = trimmed
        .strip_prefix("github_pat_")
        .or_else(|| trimmed.strip_prefix("ghp_"));
    let Some(suffix) = suffix else {
        return Err(ImeeError::Config(
            "GitHub 令牌格式不正确：仅支持 ghp_ 或 github_pat_ 开头的 Personal Access Token；请勿粘贴账号密码、OAuth 客户端密钥或其他服务的凭据。"
                .into(),
        ));
    };
    if suffix.len() < 20
        || !suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(ImeeError::Config(
            "GitHub 令牌格式不正确：令牌长度不足或包含非法字符，请从 GitHub 完整复制 Personal Access Token。"
                .into(),
        ));
    }
    Ok(trimmed.to_owned())
}

/// Encrypt a PAT for the signed-in Windows user and replace any saved token.
pub fn save_pat(paths: &AppPaths, raw: &str) -> Result<()> {
    let token = normalize_pat(raw)?;
    crate::secrets::save_secret(paths, TOKEN_SECRET, &token)
}

pub fn has_saved_token(paths: &AppPaths) -> bool {
    paths.home.join("secrets").join(TOKEN_SECRET).is_file()
}

/// Load and validate the saved PAT. A missing slot is `Ok(None)`; a present but
/// undecryptable or malformed credential is an explicit error so callers never
/// fall back to anonymous quota without telling the user.
pub fn load_saved_token(paths: &AppPaths) -> Result<Option<String>> {
    if !has_saved_token(paths) {
        return Ok(None);
    }
    let Some(raw) = crate::secrets::load_secret(paths, TOKEN_SECRET) else {
        return Err(ImeeError::Config(
            "已保存的 GitHub 令牌无法解密（凭据可能属于其他 Windows 用户或已损坏）。请在「万象词库 → GitHub 访问令牌」重新保存，或删除已保存令牌。"
                .into(),
        ));
    };
    normalize_pat(&raw)
        .map(Some)
        .map_err(|_| ImeeError::Config(
            "已保存的 GitHub 令牌内容异常，请重新保存有效的 Personal Access Token，或删除已保存令牌。"
                .into(),
        ))
}

/// Remove the saved PAT. No-op when none is stored.
pub fn remove_saved_token(paths: &AppPaths) -> Result<()> {
    crate::secrets::save_secret(paths, TOKEN_SECRET, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classic_fake() -> String {
        format!("ghp_{}", "A".repeat(36))
    }

    #[test]
    fn pat_validation_accepts_only_github_token_formats_and_never_echoes_input() {
        let classic = classic_fake();
        let fine = format!("github_pat_{}_{}", "A".repeat(22), "b_9".repeat(19));
        assert_eq!(normalize_pat(&format!("  {classic}\n")).unwrap(), classic);
        assert_eq!(normalize_pat(&fine).unwrap(), fine);
        for bad in [
            String::new(),
            "account-password-must-not-appear".into(),
            format!("ghp_{}", "A".repeat(19)),
            format!("ghp_{} B", "A".repeat(36)),
            format!("ghp_{}\nheader = \"X-Evil: 1\"", "A".repeat(36)),
            format!("github_pat_{}-bad", "A".repeat(40)),
            format!("gho_{}", "A".repeat(36)),
            "令牌".into(),
        ] {
            let err = normalize_pat(&bad).unwrap_err().to_string();
            assert!(!err.contains("account-password"), "error echoed input");
            assert!(!err.contains("X-Evil"), "error echoed injected text");
            assert!(err.contains("GitHub 令牌"), "unexpected error: {err}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrips_replaces_and_removes_github_pat_without_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(dir.path());
        let first = classic_fake();
        let second = format!("github_pat_{}_{}", "Q".repeat(22), "r_7".repeat(19));
        assert_eq!(load_saved_token(&paths).unwrap(), None);
        assert!(!has_saved_token(&paths));

        save_pat(&paths, &first).unwrap();
        let raw = std::fs::read(dir.path().join("secrets").join(TOKEN_SECRET)).unwrap();
        assert!(!raw.windows(first.len()).any(|w| w == first.as_bytes()));
        assert!(!raw.windows(4).any(|w| w == b"ghp_"));
        assert!(has_saved_token(&paths));
        assert_eq!(
            load_saved_token(&paths).unwrap().as_deref(),
            Some(first.as_str())
        );

        // Saving again must atomically replace an existing DPAPI slot.
        save_pat(&paths, &second).unwrap();
        assert_eq!(
            load_saved_token(&paths).unwrap().as_deref(),
            Some(second.as_str())
        );
        let raw = std::fs::read(dir.path().join("secrets").join(TOKEN_SECRET)).unwrap();
        assert!(!raw.windows(second.len()).any(|w| w == second.as_bytes()));

        let settings = paths.home.join("settings.json");
        assert!(
            !settings.exists(),
            "credential storage must not create settings.json"
        );
        remove_saved_token(&paths).unwrap();
        assert!(!has_saved_token(&paths));
        assert_eq!(load_saved_token(&paths).unwrap(), None);
        assert!(normalize_pat("invalid").is_err());
        assert!(save_pat(&paths, "invalid").is_err());
        assert!(!has_saved_token(&paths));
    }
}
