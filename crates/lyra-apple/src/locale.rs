//! Storefront and catalog language.
//!
//! `GET /v1/storefronts/{id}` is documented as Get a Storefront and returns
//! `defaultLanguageTag` plus `supportedLanguageTags`:
//! <https://developer.apple.com/documentation/applemusicapi/get-a-storefront>
//!
//! Catalog requests take `l`, a language tag from that list. The system locale
//! is used when the storefront lists it; otherwise the storefront default.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde_json::Value;

static SYSTEM_LANGUAGE_TAG: LazyLock<Option<String>> = LazyLock::new(|| {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(raw) = std::env::var(key)
            && let Some(tag) = locale_to_bcp47(&raw)
        {
            return Some(tag);
        }
    }
    None
});

/// Process-wide storefront → language tag cache so recreating a client or switching
/// credentials back to a seen storefront skips `GET /v1/storefronts/{id}`.
static STOREFRONT_LANGS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn cached_storefront_language(storefront: &str) -> Option<String> {
    STOREFRONT_LANGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(storefront)
        .cloned()
}

pub(crate) fn remember_storefront_language(storefront: &str, tag: &str) {
    if storefront.is_empty() || tag.is_empty() {
        return;
    }
    STOREFRONT_LANGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(storefront.to_string(), tag.to_string());
}

/// Cached `l` value for one storefront.
pub(crate) struct Cache {
    pub storefront: String,
    pub tag: String,
}

/// Configured storefront wins. A signed-in account with no configured storefront
/// must use the account code from `GET /v1/me/storefront`, never a silent `us`.
/// Signed out, catalog browsing has no account storefront and uses `us`.
pub(crate) fn resolve_storefront(
    configured: &str,
    signed_in: bool,
    account: Option<&str>,
) -> lyra_core::Result<String> {
    let configured = configured.trim();
    if !configured.is_empty() {
        return Ok(crate::encode_segment(configured));
    }
    if !signed_in {
        return Ok("us".into());
    }
    match account.map(str::trim).filter(|code| !code.is_empty()) {
        Some(code) => Ok(crate::encode_segment(code)),
        None => Err(lyra_core::Error::Other(
            "account storefront is not loaded".into(),
        )),
    }
}

/// `en_IN.UTF-8` → `en-IN`. `C` and `POSIX` are not language tags.
pub(crate) fn locale_to_bcp47(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.eq_ignore_ascii_case("C") || raw.eq_ignore_ascii_case("POSIX") {
        return None;
    }
    let token = raw.split(['.', '@']).next().unwrap_or("");
    let mut parts = token.split(['_', '-']).filter(|part| !part.is_empty());
    let lang = parts.next()?.to_ascii_lowercase();
    if lang.len() < 2 || !lang.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return None;
    }
    let Some(region) = parts.next() else {
        return Some(lang);
    };
    if region.len() == 2 && region.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        return Some(format!("{lang}-{}", region.to_ascii_uppercase()));
    }
    // Script subtags (`zh-Hans`) stay as the service published them when we only
    // have a language. A region-less tag is still a valid `l` value.
    Some(lang)
}

pub(crate) fn system_language_tag() -> Option<&'static str> {
    SYSTEM_LANGUAGE_TAG.as_deref()
}

/// Used only when the storefront resource cannot be read. The live path prefers
/// `defaultLanguageTag` from Get a Storefront.
pub(crate) fn fallback_language(storefront: &str) -> Option<&'static str> {
    Some(match storefront.trim().to_ascii_lowercase().as_str() {
        "us" => "en-US",
        "gb" | "ie" => "en-GB",
        "in" => "en-IN",
        "au" | "nz" => "en-AU",
        "ca" => "en-CA",
        "jp" => "ja-JP",
        "kr" => "ko-KR",
        "de" | "at" => "de-DE",
        "fr" => "fr-FR",
        "es" => "es-ES",
        "mx" => "es-MX",
        "br" => "pt-BR",
        "pt" => "pt-PT",
        "it" => "it-IT",
        "nl" => "nl-NL",
        "se" => "sv-SE",
        "no" => "no-NO",
        "dk" => "da-DK",
        "fi" => "fi-FI",
        "tw" => "zh-Hant-TW",
        "hk" => "zh-Hant-HK",
        "cn" => "zh-Hans-CN",
        "ru" => "ru-RU",
        "tr" => "tr-TR",
        _ => return None,
    })
}

pub(crate) fn language_from_storefront(
    system: Option<&str>,
    fallback: Option<&str>,
    value: &Value,
) -> String {
    let attrs = &value["data"][0]["attributes"];
    let default_tag = attrs
        .get("defaultLanguageTag")
        .and_then(Value::as_str)
        .or(fallback);
    let supported: Vec<&str> = attrs
        .get("supportedLanguageTags")
        .and_then(Value::as_array)
        .map(|tags| tags.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    pick_language(system, default_tag, &supported)
}

/// Prefer the system tag when the storefront lists it. Otherwise the storefront
/// default. With no supported list (the resource was missing), keep the system
/// tag so a failed lookup still speaks the user's language.
pub(crate) fn pick_language(
    system: Option<&str>,
    default_tag: Option<&str>,
    supported: &[&str],
) -> String {
    let system = system.map(str::trim).filter(|tag| !tag.is_empty());
    if !supported.is_empty() {
        if let Some(system) = system
            && let Some(hit) = supported.iter().find(|tag| same_tag(tag, system))
        {
            return (*hit).to_string();
        }
        if let Some(default_tag) = default_tag.map(str::trim).filter(|tag| !tag.is_empty()) {
            return default_tag.to_string();
        }
    }
    if let Some(system) = system {
        return system.to_string();
    }
    default_tag
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .unwrap_or("en-US")
        .to_string()
}

fn same_tag(left: &str, right: &str) -> bool {
    let left = left.trim().as_bytes();
    let right = right.trim().as_bytes();
    if left.len() != right.len() {
        return false;
    }
    left.iter().zip(right.iter()).all(|(&a, &b)| {
        let a = if a == b'_' {
            b'-'
        } else {
            a.to_ascii_lowercase()
        };
        let b = if b == b'_' {
            b'-'
        } else {
            b.to_ascii_lowercase()
        };
        a == b
    })
}

/// Catalog query pairs with `l` first. An incoming `l` is dropped so the
/// resolved tag is the one Apple sees.
pub(crate) fn catalog_pairs<'a>(
    tag: &'a str,
    query: &[(&'a str, &'a str)],
) -> Vec<(&'a str, &'a str)> {
    let mut pairs = Vec::with_capacity(query.len() + 1);
    if !tag.is_empty() {
        pairs.push(("l", tag));
    }
    for &(key, value) in query {
        if key != "l" {
            pairs.push((key, value));
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storefront_does_not_invent_us_for_a_signed_in_account() {
        assert_eq!(resolve_storefront("", false, None).unwrap(), "us");
        assert_eq!(resolve_storefront("  in ", true, Some("us")).unwrap(), "in");
        assert_eq!(resolve_storefront("", true, Some("gb")).unwrap(), "gb");
        let missing = resolve_storefront("", true, None).unwrap_err();
        assert!(missing.to_string().contains("storefront"));
        assert_eq!(
            resolve_storefront("", true, Some("  "))
                .unwrap_err()
                .to_string(),
            missing.to_string()
        );
    }

    #[test]
    fn locale_tags_follow_the_storefront_list() {
        assert_eq!(locale_to_bcp47("en_IN.UTF-8").as_deref(), Some("en-IN"));
        assert_eq!(locale_to_bcp47("en-us").as_deref(), Some("en-US"));
        assert_eq!(locale_to_bcp47("fr").as_deref(), Some("fr"));
        assert_eq!(locale_to_bcp47("C"), None);
        assert_eq!(locale_to_bcp47("POSIX"), None);
        assert_eq!(locale_to_bcp47(""), None);

        let supported = ["en-GB", "hi-IN"];
        assert_eq!(
            pick_language(Some("hi_IN"), Some("en-GB"), &supported),
            "hi-IN"
        );
        assert_eq!(
            pick_language(Some("fr-FR"), Some("en-GB"), &supported),
            "en-GB"
        );
        assert_eq!(pick_language(None, Some("en-GB"), &supported), "en-GB");
        let empty: [&str; 0] = [];
        assert_eq!(pick_language(Some("hi-IN"), None, &empty), "hi-IN");
        assert_eq!(pick_language(None, Some("ja-JP"), &empty), "ja-JP");
        assert_eq!(fallback_language("jp"), Some("ja-JP"));
        assert_eq!(fallback_language("zz"), None);
    }

    #[test]
    fn storefront_resource_picks_a_supported_language() {
        let value = serde_json::from_str::<Value>(&crate::fixture("storefront.json")).unwrap();
        assert_eq!(
            language_from_storefront(Some("hi-IN"), Some("en-US"), &value),
            "hi-IN"
        );
        assert_eq!(
            language_from_storefront(Some("fr-FR"), Some("en-US"), &value),
            "en-GB"
        );
        assert_eq!(
            language_from_storefront(None, Some("en-US"), &value),
            "en-GB"
        );
    }

    #[test]
    fn catalog_queries_send_l_and_ignore_a_caller_language() {
        let pairs = catalog_pairs(
            "hi-IN",
            &[("term", "daft"), ("l", "en-US"), ("limit", "25")],
        );
        assert_eq!(
            pairs,
            vec![("l", "hi-IN"), ("term", "daft"), ("limit", "25")]
        );
    }
}
