//! The person's Codex sign-in, read from Codex's own `auth.json` and never
//! written or refreshed here: Codex renews it, so reading it fresh for each
//! request always sees the current token.
use std::io::Read;
use std::path::PathBuf;

use serde::Deserialize;

/// Codex's sign-in file is a few kilobytes; anything larger isn't one.
const MAX_BYTES: u64 = 256 * 1024;

/// What a request needs from the sign-in.
pub(crate) struct Credentials {
    pub access_token: String,
    pub account_id: String,
    /// The ChatGPT plan, as the token names it (`pro`, `plus`, …).
    pub plan: Option<String>,
}

/// Why the sign-in can't be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AccountError {
    /// No ChatGPT sign-in: Codex isn't signed in, or signed in with an API key.
    SignedOut,
    /// The token's lifetime is over. Opening Codex renews it.
    Expired,
}

#[derive(Deserialize)]
struct AuthFile {
    #[serde(default)]
    tokens: Option<Tokens>,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    account_id: String,
}

/// `$CODEX_HOME`, else `~/.codex`, as Codex itself decides.
fn auth_path() -> Option<PathBuf> {
    let home = std::env::var_os("CODEX_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::app_paths::home_dir().map(|home| home.join(".codex")))?;
    Some(home.join("auth.json"))
}

/// The current sign-in. Blocks on a small file read.
pub(crate) fn read() -> Result<Credentials, AccountError> {
    let path = auth_path().ok_or(AccountError::SignedOut)?;
    let file = std::fs::File::open(path).map_err(|_| AccountError::SignedOut)?;
    let mut text = String::new();
    file.take(MAX_BYTES)
        .read_to_string(&mut text)
        .map_err(|_| AccountError::SignedOut)?;
    parse(&text, now_secs())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn parse(text: &str, now: u64) -> Result<Credentials, AccountError> {
    let tokens = serde_json::from_str::<AuthFile>(text)
        .ok()
        .and_then(|file| file.tokens)
        .filter(|tokens| !tokens.access_token.is_empty() && !tokens.account_id.is_empty())
        .ok_or(AccountError::SignedOut)?;
    let claims = claims(&tokens.access_token).ok_or(AccountError::SignedOut)?;
    // A minute's margin, so a request never starts on a token about to lapse.
    if claims["exp"].as_u64().is_some_and(|exp| exp <= now + 60) {
        return Err(AccountError::Expired);
    }
    let plan = claims["https://api.openai.com/auth"]["chatgpt_plan_type"]
        .as_str()
        .map(str::to_owned);
    Ok(Credentials {
        access_token: tokens.access_token,
        account_id: tokens.account_id,
        plan,
    })
}

/// A JWT's payload. The signature is the service's to check, not ours.
fn claims(token: &str) -> Option<serde_json::Value> {
    use base64::Engine;
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use base64::Engine;

    pub(crate) fn token(claims: serde_json::Value) -> String {
        let encode = |value: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(value);
        format!(
            "{}.{}.signature",
            encode(br#"{"alg":"RS256"}"#),
            encode(claims.to_string().as_bytes())
        )
    }

    fn auth(access_token: &str) -> String {
        serde_json::json!({
            "auth_mode": "chatgpt",
            "OPENAI_API_KEY": null,
            "tokens": {"id_token": "x", "access_token": access_token, "refresh_token": "r", "account_id": "acct"},
        })
        .to_string()
    }

    #[test]
    fn a_chatgpt_sign_in_gives_its_token_account_and_plan() {
        let access = token(serde_json::json!({
            "exp": 2_000,
            "https://api.openai.com/auth": {"chatgpt_plan_type": "pro"},
        }));
        let credentials = parse(&auth(&access), 1_000).unwrap();
        assert_eq!(credentials.access_token, access);
        assert_eq!(credentials.account_id, "acct");
        assert_eq!(credentials.plan.as_deref(), Some("pro"));
    }

    #[test]
    fn a_lapsing_token_is_expired_and_an_api_key_sign_in_is_signed_out() {
        let access = token(serde_json::json!({"exp": 1_030}));
        assert_eq!(
            parse(&auth(&access), 1_000).err(),
            Some(AccountError::Expired)
        );
        let api_key = r#"{"auth_mode":"apikey","OPENAI_API_KEY":"sk-x","tokens":null}"#;
        assert_eq!(parse(api_key, 1_000).err(), Some(AccountError::SignedOut));
        assert_eq!(
            parse("not json", 1_000).err(),
            Some(AccountError::SignedOut)
        );
        assert_eq!(
            parse(&auth("not-a-jwt"), 1_000).err(),
            Some(AccountError::SignedOut)
        );
    }
}
