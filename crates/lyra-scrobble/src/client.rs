//! Blocking Last.fm API 2.0 client. Write methods are signed POSTs.
//!
//! The request body carries `api_sig` and `sk`. Neither is logged, and neither is the secret
//! used to build the signature.

use std::time::Duration;

use serde_json::Value;

use crate::error::{self, ScrobbleError};
use crate::queue::QueuedScrobble;
use crate::sign;

pub(crate) const DEFAULT_API_BASE: &str = "https://ws.audioscrobbler.com/2.0/";
const AUTH_URL: &str = "https://www.last.fm/api/auth/";
const USER_AGENT: &str = "Lyra/0.1";
const BODY_LIMIT: u64 = 1_048_576;

pub(crate) struct Client {
    agent: ureq::Agent,
    api_base: String,
    api_key: String,
    api_secret: String,
}

pub(crate) struct NowPlaying {
    pub artist: String,
    pub track: String,
    pub album: String,
    pub duration_secs: u32,
    pub track_number: Option<u32>,
}

impl Client {
    pub(crate) fn new(api_base: String, api_key: String, api_secret: String) -> Self {
        Self {
            agent: agent(),
            api_base,
            api_key,
            api_secret,
        }
    }

    pub(crate) fn get_token(&self) -> Result<String, ScrobbleError> {
        let value = self.post(vec![("method".into(), "auth.getToken".into())])?;
        value
            .get("token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .map(str::to_string)
            .ok_or_else(|| ScrobbleError::Other("auth token missing".into()))
    }

    pub(crate) fn get_session(&self, token: &str) -> Result<String, ScrobbleError> {
        let value = self.post(vec![
            ("method".into(), "auth.getSession".into()),
            ("token".into(), token.to_string()),
        ])?;
        value
            .pointer("/session/key")
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .map(str::to_string)
            .ok_or_else(|| ScrobbleError::Other("session key missing".into()))
    }

    pub(crate) fn update_now_playing(
        &self,
        session_key: &str,
        track: &NowPlaying,
    ) -> Result<(), ScrobbleError> {
        let mut params = vec![
            ("method".into(), "track.updateNowPlaying".into()),
            ("sk".into(), session_key.to_string()),
            ("artist".into(), track.artist.clone()),
            ("track".into(), track.track.clone()),
        ];
        push_optional(&mut params, "album", &track.album);
        if track.duration_secs > 0 {
            params.push(("duration".into(), track.duration_secs.to_string()));
        }
        if let Some(number) = track.track_number {
            params.push(("trackNumber".into(), number.to_string()));
        }
        self.post(params).map(|_| ())
    }

    pub(crate) fn scrobble(
        &self,
        session_key: &str,
        batch: &[QueuedScrobble],
    ) -> Result<(), ScrobbleError> {
        let mut params = vec![
            ("method".into(), "track.scrobble".into()),
            ("sk".into(), session_key.to_string()),
        ];
        for (index, item) in batch.iter().enumerate() {
            params.push((format!("artist[{index}]"), item.artist.clone()));
            params.push((format!("track[{index}]"), item.track.clone()));
            params.push((format!("timestamp[{index}]"), item.timestamp.to_string()));
            if !item.album.is_empty() {
                params.push((format!("album[{index}]"), item.album.clone()));
            }
            if item.duration_secs > 0 {
                params.push((format!("duration[{index}]"), item.duration_secs.to_string()));
            }
            if let Some(number) = item.track_number {
                params.push((format!("trackNumber[{index}]"), number.to_string()));
            }
        }
        self.post(params).map(|_| ())
    }

    fn post(&self, mut params: Vec<(String, String)>) -> Result<Value, ScrobbleError> {
        let method = params
            .iter()
            .find(|(key, _)| key == "method")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        log::debug!("last.fm {method}");
        params.push(("api_key".into(), self.api_key.clone()));
        let sig = sign::sign(&params, &self.api_secret);
        params.push(("api_sig".into(), sig));
        params.push(("format".into(), "json".into()));
        self.send(&params)
    }

    fn send(&self, params: &[(String, String)]) -> Result<Value, ScrobbleError> {
        let pairs: Vec<(&str, &str)> = params
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let mut response = self
            .agent
            .post(&self.api_base)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .send_form(pairs)
            .map_err(map_ureq)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_string()
            .map_err(map_ureq)?;
        error::parse_response(status, &body)
    }
}

fn push_optional(params: &mut Vec<(String, String)>, key: &str, value: &str) {
    if !value.is_empty() {
        params.push((key.to_string(), value.to_string()));
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_resolve(Some(Duration::from_secs(4)))
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_send_request(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(12)))
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn map_ureq(err: ureq::Error) -> ScrobbleError {
    // ureq's Display is the URL plus the I/O error. Secrets live in the POST body, not the URL.
    ScrobbleError::Network(err.to_string())
}

pub(crate) fn auth_url(api_key: &str, token: &str) -> String {
    format!(
        "{AUTH_URL}?api_key={}&token={}",
        percent_encode(api_key),
        percent_encode(token)
    )
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    out
}
