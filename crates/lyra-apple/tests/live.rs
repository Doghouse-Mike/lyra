//! Opt-in check against the live web player. Run with `cargo test -p lyra-apple -- --ignored`.

use lyra_core::Catalog;

#[test]
#[ignore = "hits music.apple.com"]
fn live_developer_token_and_search() {
    let token = lyra_apple::AppleMusic::fetch_developer_token().expect("developer token");
    assert!(
        token.starts_with("eyJ") && token.matches('.').count() == 2,
        "developer token was not a JWT"
    );
    let client = client_with(token);
    let results = client.search("daft punk").expect("catalog search");
    let hit = results.top.iter().any(|item| {
        item.title().eq_ignore_ascii_case("daft punk")
            || item.subtitle().eq_ignore_ascii_case("daft punk")
    }) || results
        .artists
        .iter()
        .any(|artist| artist.name.eq_ignore_ascii_case("daft punk"))
        || results
            .songs
            .iter()
            .any(|song| song.artist.eq_ignore_ascii_case("daft punk"));
    assert!(hit, "expected Daft Punk in the us catalog search");
    assert!(
        results.songs.iter().any(|song| song.album_id.is_some()),
        "search songs should include album ids"
    );
    assert!(
        results
            .songs
            .iter()
            .any(|song| song.artist_id.as_deref() == Some("5468295")),
        "search songs should include the Daft Punk artist id"
    );
}

#[test]
#[ignore = "hits music.apple.com"]
fn live_album_artist_and_artwork() {
    let client = client();
    let album = client.album("697194953").expect("Discovery");
    assert_eq!(album.title, "Discovery");
    assert_eq!(album.artist, "Daft Punk");
    assert!(
        album.tracks.len() >= 10,
        "expected the Discovery track list"
    );
    assert!(
        album
            .tracks
            .iter()
            .any(|track| track.title == "One More Time"),
        "missing One More Time"
    );
    let art = album.artwork.expect("album artwork");
    let url = art.url(360);
    assert!(url.contains("360x360"), "{url}");
    assert!(!url.contains("{w}"), "{url}");
    let bytes = client.image(&url).expect("artwork bytes");
    assert!(
        bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "artwork was not a JPEG"
    );

    let artist = client.artist("5468295").expect("Daft Punk");
    assert_eq!(artist.name, "Daft Punk");
    assert!(
        !artist.top_songs.is_empty(),
        "artist top songs should not be empty"
    );
    let ids: Vec<&str> = artist
        .albums
        .iter()
        .map(|album| album.id.as_str())
        .collect();
    assert!(
        ids.contains(&"697194953"),
        "discography missing Discovery: {ids:?}"
    );
    assert!(
        ids.contains(&"696884422"),
        "discography missing Homework: {ids:?}"
    );
    let discovery = ids.iter().position(|id| *id == "697194953");
    let drumless = ids.iter().position(|id| *id == "1708115055");
    if let (Some(discovery), Some(drumless)) = (discovery, drumless) {
        assert!(
            discovery < drumless,
            "Discovery should sort ahead of the drumless edition"
        );
    }

    let compilation = client
        .album("1440812619")
        .expect("NOW That's What I Call Disney 3");
    let track = compilation
        .tracks
        .iter()
        .find(|track| track.artist == "Owl City")
        .expect("Owl City track");
    assert_eq!(track.artist_id.as_deref(), Some("264481094"));
}

fn client() -> lyra_apple::AppleMusic {
    client_with(lyra_apple::AppleMusic::fetch_developer_token().expect("developer token"))
}

fn client_with(token: String) -> lyra_apple::AppleMusic {
    lyra_apple::AppleMusic::new(lyra_core::Credentials {
        developer_token: token,
        storefront: "us".into(),
        ..lyra_core::Credentials::default()
    })
}
