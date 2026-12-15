//! Library playlist writes.
//!
//! Documented calls (a music user token is required). This client posts them to
//! `amp-api.music.apple.com`, the host the rest of the crate already allows.
//! The published paths are the same on `api.music.apple.com`:
//!
//! - Create: `POST /v1/me/library/playlists` → 201, playlist resource.
//!   <https://developer.apple.com/documentation/applemusicapi/create-a-new-library-playlist>
//! - Append tracks: `POST /v1/me/library/playlists/{id}/tracks` → 204, empty body.
//!   Apple adds tracks at the end and does not reorder.
//!   <https://developer.apple.com/documentation/applemusicapi/add-tracks-to-a-library-playlist>
//!
//! The Playlists section of the Apple Music API lists those two writes and
//! nothing else under "Creating and Modifying User Playlists": no rename, no
//! description update, and no delete.
//! <https://developer.apple.com/documentation/applemusicapi/playlists-api>
//!
//! `canEdit` on the library playlist resource is false for editorial playlists
//! (the Get a Library Playlist example is "Piano Chill" with `canEdit: false`).
//! <https://developer.apple.com/documentation/applemusicapi/get-a-library-playlist>

use lyra_core::{Playlist, Track};
use serde_json::{Value, json};

use crate::{API_BASE, AppleMusic, encode_segment, map};

/// A create or append request, built without I/O so tests can pin the fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlaylistWrite {
    method: &'static str,
    url: String,
    body: Value,
}

impl PlaylistWrite {
    #[cfg(test)]
    fn fixture_text(&self) -> String {
        format!(
            "{} {}\n{}",
            self.method,
            self.url,
            serde_json::to_string(&self.body).unwrap_or_default()
        )
    }
}

/// `POST /v1/me/library/playlists`. Description and tracks are omitted when empty.
pub(crate) fn create_library_playlist(
    client: &AppleMusic,
    name: &str,
    description: Option<&str>,
    tracks: &[Track],
) -> lyra_core::Result<Playlist> {
    client.require_user()?;
    let request = create_request(name, description, tracks)?;
    let posted = client.post_playlist(&request)?;
    let value: Value = serde_json::from_slice(&posted)
        .map_err(|_| lyra_core::Error::Other("invalid JSON response".into()))?;
    playlist_from_create_response(&value, tracks)
}

/// `POST /v1/me/library/playlists/{id}/tracks`. An empty track list does not call.
pub(crate) fn add_playlist_tracks(
    client: &AppleMusic,
    id: &str,
    tracks: &[Track],
) -> lyra_core::Result<()> {
    client.require_user()?;
    let Some(request) = add_request(id, tracks)? else {
        return Ok(());
    };
    let _body = client.post_playlist(&request)?;
    Ok(())
}

fn create_request(
    name: &str,
    description: Option<&str>,
    tracks: &[Track],
) -> lyra_core::Result<PlaylistWrite> {
    let name = name.trim();
    if name.is_empty() {
        return Err(lyra_core::Error::Other("playlist name is empty".into()));
    }
    let mut attributes = json!({ "name": name });
    if let Some(description) = description.map(str::trim).filter(|text| !text.is_empty()) {
        attributes["description"] = json!(description);
    }
    let mut body = json!({ "attributes": attributes });
    let refs = track_refs(tracks);
    if !refs.is_empty() {
        body["relationships"] = json!({ "tracks": { "data": refs } });
    }
    Ok(PlaylistWrite {
        method: "POST",
        url: format!("{API_BASE}/v1/me/library/playlists"),
        body,
    })
}

/// `None` when every track id is blank: nothing to append, and no request to send.
fn add_request(id: &str, tracks: &[Track]) -> lyra_core::Result<Option<PlaylistWrite>> {
    let id = id.trim();
    if id.is_empty() {
        return Err(lyra_core::Error::NotFound);
    }
    let refs = track_refs(tracks);
    if refs.is_empty() {
        return Ok(None);
    }
    let encoded = encode_segment(id);
    Ok(Some(PlaylistWrite {
        method: "POST",
        url: format!("{API_BASE}/v1/me/library/playlists/{encoded}/tracks"),
        body: json!({ "data": refs }),
    }))
}

/// Catalog songs use `songs`. Library-only ids (`i.…`) use `library-songs`.
/// Music videos use the matching video type. Apple's add call takes either.
fn track_refs(tracks: &[Track]) -> Vec<Value> {
    tracks
        .iter()
        .filter_map(|track| {
            let id = track.id.trim();
            if id.is_empty() {
                return None;
            }
            let library = id.starts_with("i.");
            let kind = match (library, track.is_music_video) {
                (true, true) => "library-music-videos",
                (true, false) => "library-songs",
                (false, true) => "music-videos",
                (false, false) => "songs",
            };
            Some(json!({ "id": id, "type": kind }))
        })
        .collect()
}

/// The 201 body is a playlists response. Tracks are often absent there; the
/// ones we sent stay on the playlist so the new page is not empty.
fn playlist_from_create_response(value: &Value, tracks: &[Track]) -> lyra_core::Result<Playlist> {
    let resource = value
        .get("data")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .ok_or(lyra_core::Error::NotFound)?;
    let mut playlist =
        map::map_playlist_resource(resource, Vec::new()).ok_or(lyra_core::Error::NotFound)?;
    if playlist.id.trim().is_empty() {
        return Err(lyra_core::Error::NotFound);
    }
    playlist.is_library = true;
    if playlist.tracks.is_empty() {
        playlist.tracks = tracks
            .iter()
            .filter(|track| !track.id.trim().is_empty())
            .cloned()
            .collect();
    }
    Ok(playlist)
}

impl AppleMusic {
    fn post_playlist(&self, request: &PlaylistWrite) -> lyra_core::Result<Vec<u8>> {
        if request.method != "POST" {
            return Err(lyra_core::Error::Other("refused playlist request".into()));
        }
        self.post_api(&request.url, Some(&request.body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyra_core::Credentials;

    fn track(id: &str, video: bool) -> Track {
        Track {
            id: id.into(),
            title: "Halo".into(),
            is_music_video: video,
            ..Track::default()
        }
    }

    #[test]
    fn create_request_matches_the_fixture_and_carries_no_token() {
        let request = create_request(
            "Harbour Lights",
            Some("Night drives"),
            &[
                track("907242702", false),
                track("i.4Xk", false),
                track("  ", false),
                track("159468287", true),
            ],
        )
        .unwrap();
        let fixture = include_str!("../tests/fixtures/create_playlist_request.txt").trim_end();
        assert_eq!(request.fixture_text(), fixture);
        assert!(!request.fixture_text().contains("Bearer"));
        assert!(!request.fixture_text().contains("Media-User-Token"));
        assert!(!request.fixture_text().to_lowercase().contains("token"));
        let bare = create_request("  Only Name  ", Some("   "), &[]).unwrap();
        assert_eq!(bare.body, json!({ "attributes": { "name": "Only Name" } }));
        assert!(create_request("   ", None, &[]).is_err());
    }

    #[test]
    fn add_request_matches_the_fixture_and_encodes_the_id() {
        let request = add_request(
            "p.RB1AAkGsv74Zkl",
            &[track("907242702", false), track("i.4Xk", false)],
        )
        .unwrap()
        .unwrap();
        let fixture = include_str!("../tests/fixtures/add_playlist_tracks_request.txt").trim_end();
        assert_eq!(request.fixture_text(), fixture);
        assert!(!request.fixture_text().contains("Bearer"));
        let encoded = add_request("p.a/b", &[track("1", false)]).unwrap().unwrap();
        assert!(encoded.url.ends_with("/playlists/p.a%2Fb/tracks"));
        assert_eq!(encoded.url.matches("playlists/").count(), 1);
        assert!(add_request("  ", &[track("1", false)]).is_err());
        assert!(add_request("p.1", &[track("  ", false)]).unwrap().is_none());
    }

    #[test]
    fn create_response_keeps_the_sent_tracks_and_can_edit() {
        let value: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/create_playlist_response.json"
        ))
        .unwrap();
        let playlist = playlist_from_create_response(&value, &[track("907242702", false)]).unwrap();
        assert_eq!(playlist.id, "p.RB1AAkGsv74Zkl");
        assert_eq!(playlist.title, "Harbour Lights");
        assert_eq!(playlist.description.as_deref(), Some("Night drives"));
        assert!(playlist.is_library);
        assert!(playlist.can_edit);
        assert_eq!(playlist.date_added.as_deref(), Some("2021-09-30T13:28:29Z"));
        assert_eq!(playlist.tracks.len(), 1);
        assert_eq!(playlist.tracks[0].id, "907242702");
        let err = playlist_from_create_response(&json!({ "data": [] }), &[]).unwrap_err();
        assert!(matches!(err, lyra_core::Error::NotFound));
    }

    #[test]
    fn writes_do_not_call_the_network_when_signed_out_or_unnamed() {
        let signed_out = AppleMusic::new(Credentials::default());
        let err = create_library_playlist(&signed_out, "Harbour", None, &[]).unwrap_err();
        assert!(matches!(err, lyra_core::Error::Unauthorized));
        let err = add_playlist_tracks(&signed_out, "p.1", &[track("1", false)]).unwrap_err();
        assert!(matches!(err, lyra_core::Error::Unauthorized));

        let signed_in = AppleMusic::new(Credentials {
            developer_token: "dev-token".into(),
            media_user_token: "user-token".into(),
            storefront: "us".into(),
        });
        let missing = create_library_playlist(&signed_in, "  ", None, &[]).unwrap_err();
        assert!(missing.to_string().contains("name"));
        assert!(
            !missing.to_string().contains("user-token"),
            "errors must not echo the media user token"
        );
        add_playlist_tracks(&signed_in, "p.1", &[]).unwrap();
    }

    #[test]
    fn playlist_post_refuses_an_off_host_url() {
        let client = AppleMusic::new(Credentials {
            developer_token: "dev-token".into(),
            media_user_token: "user-token".into(),
            storefront: "us".into(),
        });
        let stolen = PlaylistWrite {
            method: "POST",
            url: "https://evil.example/v1/me/library/playlists?token=secret".into(),
            body: json!({}),
        };
        let err = client.post_playlist(&stolen).unwrap_err();
        assert!(err.to_string().contains("refused"));
        assert!(!err.to_string().contains("secret"));
        assert!(!err.to_string().contains("user-token"));
    }
}
