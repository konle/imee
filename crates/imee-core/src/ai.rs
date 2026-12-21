//! AI configuration helpers. Model transport lives in the replaceable
//! `imee-ai-host` process; credentials never enter settings.json.

use crate::config::AppPaths;
use crate::error::Result;

const AI_KEY_SECRET: &str = "ai_api_key.dpapi";

/// Encrypt an API key with Windows DPAPI for the current user and store only
/// ciphertext under the Imee home. An empty key removes the stored secret.
pub fn save_ai_api_key(paths: &AppPaths, key: &str) -> Result<()> {
    crate::secrets::save_secret(paths, AI_KEY_SECRET, key)
}

/// Decrypt the current user's API key. Missing or undecryptable credentials
/// return None; callers report a configuration error only when remote AI is used.
pub fn load_ai_api_key(paths: &AppPaths) -> Option<String> {
    crate::secrets::load_secret(paths, AI_KEY_SECRET)
}
