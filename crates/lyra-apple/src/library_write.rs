//! Add a catalog resource to the signed-in library.
//!
//! Documented call:
//! `POST /v1/me/library?ids[songs]={id}` (also `ids[albums]`, `ids[playlists]`,
//! `ids[music-videos]`) → 202 Accepted, empty body.
//! <https://developer.apple.com/documentation/applemusicapi/add-a-resource-to-a-library>
//!
//! The published Apple Music API index has no remove-from-library endpoint.
//! `DELETE /v1/me/library/playlists/{id}` deletes a library playlist; it does
//! not take a song, album, or music video out of the library. This client
//! therefore only adds.
//!
//! Membership is not returned by this POST. Callers read it from the `library`
//! relationship (`include=library`) on the catalog resource.
//! <https://developer.apple.com/documentation/applemusicapi/song/relationships-data.dictionary>

use lyra_core::LibraryAdd;

use crate::{API_BASE, AppleMusic, encode_segment};

/// Request that [`AppleMusic::add_catalog_to_library`] sends. Built without I/O
/// so tests can pin the fixture and never touch a library or a token.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LibraryAddRequest {
    method: &'static str,
    url: String,
}

impl LibraryAddRequest {
    #[cfg(test)]
    fn fixture_line(&self) -> String {
        format!("{} {}", self.method, self.url)
    }
}

impl AppleMusic {
    /// Adds one catalog resource. HTTP 202 (any 2xx) with an empty body is success.
    pub(crate) fn add_catalog_to_library(
        &self,
        kind: LibraryAdd,
        catalog_id: &str,
    ) -> lyra_core::Result<()> {
        self.require_user()?;
        let request = library_add_request(kind, catalog_id)?;
        self.post_library_add(&request)
    }
}

fn query_key(kind: LibraryAdd) -> &'static str {
    match kind {
        LibraryAdd::Song => "ids[songs]",
        LibraryAdd::Album => "ids[albums]",
        LibraryAdd::Playlist => "ids[playlists]",
        LibraryAdd::MusicVideo => "ids[music-videos]",
    }
}

fn library_add_request(kind: LibraryAdd, catalog_id: &str) -> lyra_core::Result<LibraryAddRequest> {
    let id = catalog_id.trim();
    if id.is_empty() {
        return Err(lyra_core::Error::NotFound);
    }
    let encoded = encode_segment(id);
    Ok(LibraryAddRequest {
        method: "POST",
        url: format!("{API_BASE}/v1/me/library?{}={encoded}", query_key(kind)),
    })
}

impl AppleMusic {
    fn post_library_add(&self, request: &LibraryAddRequest) -> lyra_core::Result<()> {
        if request.method != "POST" {
            return Err(lyra_core::Error::Other("refused library add".into()));
        }
        let _body = self.post_api(&request.url, None)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppleMusic;
    use lyra_core::{Credentials, LibraryAdd};

    #[test]
    fn library_add_requests_match_the_documented_query() {
        let cases = [
            (
                LibraryAdd::Song,
                "907242702",
                "POST https://amp-api.music.apple.com/v1/me/library?ids[songs]=907242702",
            ),
            (
                LibraryAdd::Album,
                "1440935467",
                "POST https://amp-api.music.apple.com/v1/me/library?ids[albums]=1440935467",
            ),
            (
                LibraryAdd::Playlist,
                "pl.f4d106fed2bd41149aaacabb233eb5eb",
                "POST https://amp-api.music.apple.com/v1/me/library?ids[playlists]=pl.f4d106fed2bd41149aaacabb233eb5eb",
            ),
            (
                LibraryAdd::MusicVideo,
                "1444870426",
                "POST https://amp-api.music.apple.com/v1/me/library?ids[music-videos]=1444870426",
            ),
        ];
        for (kind, id, fixture) in cases {
            let request = library_add_request(kind, id).unwrap();
            assert_eq!(request.fixture_line(), fixture);
            assert_eq!(request.method, "POST");
            assert!(
                request
                    .url
                    .starts_with(&crate::absolute_api("/v1/me/library"))
            );
            assert!(!request.fixture_line().contains("Bearer"));
            assert!(!request.fixture_line().contains("Media-User-Token"));
            assert!(!request.url.contains("/v1/me/ratings"));
        }
    }

    #[test]
    fn library_add_encodes_the_id_and_rejects_empty() {
        let request = library_add_request(LibraryAdd::Song, "  1&ids[albums]=2  ").unwrap();
        assert_eq!(
            request.fixture_line(),
            "POST https://amp-api.music.apple.com/v1/me/library?ids[songs]=1%26ids%5Balbums%5D%3D2"
        );
        assert_eq!(request.url.matches("ids[songs]=").count(), 1);
        assert!(library_add_request(LibraryAdd::Album, "").is_err());
        assert!(library_add_request(LibraryAdd::Playlist, "   ").is_err());
    }

    #[test]
    fn add_does_not_call_the_network_when_signed_out_or_the_id_is_blank() {
        let signed_out = AppleMusic::new(Credentials::default());
        let err = signed_out
            .add_catalog_to_library(LibraryAdd::Song, "907242702")
            .unwrap_err();
        assert!(matches!(err, lyra_core::Error::Unauthorized));

        let signed_in = AppleMusic::new(Credentials {
            developer_token: "dev-token".into(),
            media_user_token: "user-token".into(),
            storefront: "us".into(),
        });
        let missing = signed_in
            .add_catalog_to_library(LibraryAdd::Album, "  ")
            .unwrap_err();
        assert!(matches!(missing, lyra_core::Error::NotFound));
    }

    #[test]
    fn library_post_refuses_an_off_host_url() {
        let client = AppleMusic::new(Credentials {
            developer_token: "dev-token".into(),
            media_user_token: "user-token".into(),
            storefront: "us".into(),
        });
        let stolen = LibraryAddRequest {
            method: "POST",
            url: "https://evil.example/v1/me/library?ids[songs]=1&token=secret".into(),
        };
        let err = client.post_library_add(&stolen).unwrap_err();
        assert!(err.to_string().contains("refused"));
        assert!(!err.to_string().contains("secret"));
    }
}
