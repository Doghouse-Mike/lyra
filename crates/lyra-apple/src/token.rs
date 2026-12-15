//! Developer JWT scraped from music.apple.com's web player bundle.
//!
//! The live bundle's token header is `{"typ":"JWT",…}` (`eyJ0…`), not `{"alg":…}` (`eyJh…`).
//! MusicKit's `developerToken` is the JWT whose payload `iss` is `AMPWebPlay`; other JWTs in
//! the same file are metrics/SDK tokens and are rejected by amp-api.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{USER_AGENT, agent};

const BROWSE_URL: &str = "https://music.apple.com/us/browse";
const PAGE_LIMIT: u64 = 8 * 1024 * 1024;
const SCRIPT_LIMIT: u64 = 32 * 1024 * 1024;
const FRESH_SLACK_SECS: u64 = 60 * 60;
const WEB_PLAY_ISS: &str = "AMPWebPlay";

static JWT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+").expect("jwt regex")
});

static BUNDLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)/assets/index[~-][A-Za-z0-9_-]+\.js").expect("bundle regex"));

static MEMORY: Mutex<Option<CachedToken>> = Mutex::new(None);
/// Serializes web-bundle scraping so concurrent startup calls share one fetch.
static SCRAPE_LOCK: Mutex<()> = Mutex::new(());
/// Shared agent for static [`fetch_developer_token`] calls so HTML + JS reuse TLS.
static SHARED_AGENT: LazyLock<ureq::Agent> = LazyLock::new(agent);

struct CachedToken {
    token: String,
    exp: u64,
}

#[derive(Serialize, Deserialize)]
struct TokenFile {
    token: String,
    exp: u64,
}

pub(crate) fn fetch_developer_token() -> lyra_core::Result<String> {
    fetch_developer_token_with(&SHARED_AGENT)
}

pub(crate) fn fetch_developer_token_with(http: &ureq::Agent) -> lyra_core::Result<String> {
    let now = unix_now();
    if let Some(token) = cached(now) {
        return Ok(token);
    }
    let _guard = SCRAPE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(token) = cached(unix_now()) {
        return Ok(token);
    }
    let token = scrape(http)?;
    if let Some(exp) = jwt_exp(&token) {
        remember(&token, exp);
        if let Err(err) = write_cache(&token, exp) {
            log::warn!("developer token cache write failed: {err}");
        }
    }
    Ok(token)
}

/// True while `exp` is more than one hour after `now`.
pub(crate) fn token_fresh(exp: u64, now: u64) -> bool {
    exp > now.saturating_add(FRESH_SLACK_SECS)
}

/// Whether a developer token already on the client can be sent as-is.
///
/// A JWT inside an hour of `exp` is not reused, signed in or not. Keeping an
/// expired token paired with the media-user token makes every catalog and
/// playback call 401 until the process restarts. A token with no `exp` claim
/// is still sent; the caller cannot tell that it has lapsed.
#[cfg(test)]
pub(crate) fn reuse_stored_developer_token(token: &str, _media_user_token: &str, now: u64) -> bool {
    if token.is_empty() {
        return false;
    }
    match jwt_exp(token) {
        Some(exp) => token_fresh(exp, now),
        None => true,
    }
}

/// Payload `exp` (unix seconds). No signature check.
pub(crate) fn jwt_exp(token: &str) -> Option<u64> {
    let payload = jwt_payload(token)?;
    payload.get("exp")?.as_u64()
}

fn cached(now: u64) -> Option<String> {
    {
        let guard = MEMORY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(hit) = guard.as_ref()
            && token_fresh(hit.exp, now)
        {
            return Some(hit.token.clone());
        }
    }
    let file = read_cache()?;
    if token_fresh(file.exp, now) && JWT_RE.is_match(&file.token) {
        remember(&file.token, file.exp);
        return Some(file.token);
    }
    None
}

fn remember(token: &str, exp: u64) {
    let mut guard = MEMORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = Some(CachedToken {
        token: token.to_string(),
        exp,
    });
}

fn scrape(http: &ureq::Agent) -> lyra_core::Result<String> {
    let html = get_text(http, BROWSE_URL, PAGE_LIMIT)?;
    let path = bundle_path(&html)
        .ok_or_else(|| lyra_core::Error::Other("web player script not found".into()))?;
    let script_url = format!("https://music.apple.com{path}");
    let js = get_text(http, &script_url, SCRIPT_LIMIT)?;
    select_developer_token(&js)
        .ok_or_else(|| lyra_core::Error::Other(format!("developer token not found in {path}")))
}

pub(crate) fn select_developer_token(js: &str) -> Option<String> {
    let mut fallback = None;
    for hit in JWT_RE.find_iter(js) {
        let token = hit.as_str();
        let Some(payload) = jwt_payload(token) else {
            continue;
        };
        if payload.get("exp").and_then(|v| v.as_u64()).is_none() {
            continue;
        }
        if fallback.is_none() {
            fallback = Some(token.to_string());
        }
        if payload.get("iss").and_then(|v| v.as_str()) == Some(WEB_PLAY_ISS) {
            return Some(token.to_string());
        }
    }
    fallback
}

fn bundle_path(html: &str) -> Option<String> {
    let mut fallback = None;
    for hit in BUNDLE_RE.find_iter(html) {
        let path = hit.as_str();
        if path.contains("index~") {
            return Some(path.to_string());
        }
        if fallback.is_none() {
            fallback = Some(path.to_string());
        }
    }
    fallback
}

fn jwt_payload(token: &str) -> Option<serde_json::Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = base64url_decode(payload)?;
    serde_json::from_slice(&bytes).ok()
}

pub(crate) fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    if input.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for byte in input.bytes() {
        if byte == b'=' {
            continue;
        }
        buf = (buf << 6) | u32::from(value(byte)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            let decoded = (buf >> bits) & 0xff;
            out.push(decoded as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn get_text(http: &ureq::Agent, url: &str, limit: u64) -> lyra_core::Result<String> {
    let fetched = crate::get_limited(
        http,
        url,
        &[
            ("User-Agent", USER_AGENT),
            (
                "Accept",
                "text/html,application/xhtml+xml,application/javascript,*/*",
            ),
            ("Accept-Language", "en-US,en;q=0.9"),
        ],
        &[],
        limit,
        crate::browse_host_allowed,
    )?;
    if let Some(err) = crate::map_http_status(fetched.status, fetched.retry_after) {
        return Err(err);
    }
    String::from_utf8(fetched.body)
        .map_err(|_| lyra_core::Error::Other("response was not utf-8".into()))
}

fn cache_path() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("lyra").join("devtoken.json"))
}

fn read_cache() -> Option<TokenFile> {
    let path = cache_path()?;
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_cache(token: &str, exp: u64) -> std::io::Result<()> {
    let Some(path) = cache_path() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let body = serde_json::to_vec(&TokenFile {
        token: token.to_string(),
        exp,
    })
    .map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, &body)?;
    if std::fs::rename(&tmp, &path).is_err() {
        write_private(&path, &body)?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)?;
        file.flush()
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)
    }
}

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_jwt_exp() {
        let raw = crate::fixture("jwt.json");
        let file: serde_json::Value = serde_json::from_str(&raw).expect("jwt fixture");
        let token = file["token"].as_str().expect("token");
        let exp = jwt_exp(token).expect("exp");
        assert_eq!(exp, file["exp"].as_u64().expect("fixture exp"));
        assert_eq!(exp, 1_893_456_000);
        let payload = jwt_payload(token).expect("payload");
        assert_eq!(payload["iss"].as_str(), Some("AMPWebPlay"));
    }

    #[test]
    fn alg_first_jwt_also_decodes() {
        // `{"alg":"ES256",…}` encodes to the `eyJh…` shape called out in the crate contract.
        let token = "eyJhbGciOiJFUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJBTVBXZWJQbGF5IiwiZXhwIjoxODkzNDU2MDAwfQ.bm90LWEtcmVhbC1zaWduYXR1cmU";
        assert!(token.starts_with("eyJh"));
        assert_eq!(jwt_exp(token), Some(1_893_456_000));
    }

    #[test]
    fn prefers_web_play_issuer() {
        let decoy = "eyJ0eXAiOiJKV1QiLCJhbGciOiJub25lIn0.eyJpc3MiOiJvdGhlciIsImV4cCI6MX0.e30";
        let web = crate::fixture("jwt.json");
        let file: serde_json::Value = serde_json::from_str(&web).unwrap();
        let web = file["token"].as_str().unwrap();
        let js = format!(r#"const other="{decoy}";const $a="{web}";"#);
        let picked = select_developer_token(&js).expect("token");
        assert_eq!(
            jwt_payload(&picked).unwrap()["iss"].as_str(),
            Some("AMPWebPlay")
        );
        assert_ne!(picked, decoy);
    }

    #[test]
    fn signed_out_developer_token_is_not_reused_after_it_expires() {
        let token = "eyJhbGciOiJFUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJBTVBXZWJQbGF5IiwiZXhwIjoxODkzNDU2MDAwfQ.bm90LWEtcmVhbC1zaWduYXR1cmU";
        let exp = 1_893_456_000;
        assert!(reuse_stored_developer_token(token, "", exp - 3601));
        assert!(!reuse_stored_developer_token(token, "", exp - 3600));
        assert!(!reuse_stored_developer_token(token, "", exp + 10));
        assert!(!reuse_stored_developer_token(token, "mut", exp + 10));
        assert!(reuse_stored_developer_token(token, "mut", exp - 3601));
        assert!(!reuse_stored_developer_token("", "mut", exp));
        assert!(reuse_stored_developer_token("not-a-jwt", "", exp));
    }

    #[test]
    fn freshness_requires_more_than_one_hour() {
        let now = 1_000_000;
        assert!(!token_fresh(now + 3600, now));
        assert!(token_fresh(now + 3601, now));
        assert!(!token_fresh(now, now));
    }

    #[test]
    fn finds_index_tilde_bundle() {
        let html = r#"<script type="module" src="/assets/index~BNq2E3hH4J.js"></script>"#;
        assert_eq!(
            bundle_path(html).as_deref(),
            Some("/assets/index~BNq2E3hH4J.js")
        );
        let dashed = r#"<link href="/assets/index-abc123.js">"#;
        assert_eq!(
            bundle_path(dashed).as_deref(),
            Some("/assets/index-abc123.js")
        );
    }
}
