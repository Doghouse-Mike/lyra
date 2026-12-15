//! music.apple.com links for Share / Copy Link.
//!
//! `https://music.apple.com/{storefront}/{album|song|artist|playlist|music-video}/{slug?}/{id}`
//! Album tracks use `album/{slug?}/{albumId}?i={songId}`. The slug is optional;
//! Apple resolves the id either way.

/// Two-letter storefront, or `us` when the account has not reported one.
pub fn storefront(raw: &str) -> String {
    let code = raw.trim().to_ascii_lowercase();
    if code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_lowercase()) {
        code
    } else {
        "us".into()
    }
}

/// `Midnight Arcade` → `midnight-arcade`. Empty when the title has no letters or digits.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut hyphen = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            hyphen = false;
        } else if !hyphen && !out.is_empty() {
            out.push('-');
            hyphen = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

pub fn album_link(storefront_raw: &str, id: &str, title: &str) -> Option<String> {
    resource_link(storefront_raw, "album", id, title)
}

pub fn artist_link(storefront_raw: &str, id: &str, name: &str) -> Option<String> {
    resource_link(storefront_raw, "artist", id, name)
}

pub fn playlist_link(storefront_raw: &str, id: &str, title: &str) -> Option<String> {
    resource_link(storefront_raw, "playlist", id, title)
}

/// A song, or a music video when `music_video` is set.
///
/// A song that belongs to an album uses the album URL with `?i={songId}`.
/// A music video uses `music-video/{id}` even when it also names an album.
pub fn song_link(
    storefront_raw: &str,
    song_id: &str,
    song_title: &str,
    album_id: Option<&str>,
    album_title: &str,
    music_video: bool,
) -> Option<String> {
    let song_id = song_id.trim();
    if song_id.is_empty() {
        return None;
    }
    if music_video {
        return resource_link(storefront_raw, "music-video", song_id, song_title);
    }
    if let Some(album_id) = album_id.map(str::trim).filter(|id| !id.is_empty()) {
        let slug_source = if album_title.trim().is_empty() {
            song_title
        } else {
            album_title
        };
        let mut url = resource_link(storefront_raw, "album", album_id, slug_source)?;
        url.push_str("?i=");
        url.push_str(&encode_segment(song_id));
        return Some(url);
    }
    resource_link(storefront_raw, "song", song_id, song_title)
}

fn resource_link(storefront_raw: &str, kind: &str, id: &str, title: &str) -> Option<String> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    let mut url = format!(
        "https://music.apple.com/{}/{kind}/",
        storefront(storefront_raw)
    );
    let slug = slug(title);
    if !slug.is_empty() {
        url.push_str(&slug);
        url.push('/');
    }
    url.push_str(&encode_segment(id));
    Some(url)
}

fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_cover_each_kind_and_album_tracks_use_the_song_query() {
        assert_eq!(
            album_link("us", "1440935467", "1989 (Deluxe)").as_deref(),
            Some("https://music.apple.com/us/album/1989-deluxe/1440935467")
        );
        assert_eq!(
            song_link(
                "GB",
                "1440935470",
                "Blank Space",
                Some("1440935467"),
                "1989",
                false
            )
            .as_deref(),
            Some("https://music.apple.com/gb/album/1989/1440935467?i=1440935470")
        );
        assert_eq!(
            song_link("us", "1", "Signal", None, "", false).as_deref(),
            Some("https://music.apple.com/us/song/signal/1")
        );
        assert_eq!(
            song_link("us", "9", "Shake It Off", Some("144"), "1989", true).as_deref(),
            Some("https://music.apple.com/us/music-video/shake-it-off/9")
        );
        assert_eq!(
            artist_link("", "159260351", "Taylor Swift").as_deref(),
            Some("https://music.apple.com/us/artist/taylor-swift/159260351")
        );
        assert_eq!(
            playlist_link("in", "pl.abc", "Today's Hits").as_deref(),
            Some("https://music.apple.com/in/playlist/today-s-hits/pl.abc")
        );
    }

    #[test]
    fn slug_is_optional_and_blank_ids_are_rejected() {
        assert_eq!(
            album_link("us", "1440935467", "  ").as_deref(),
            Some("https://music.apple.com/us/album/1440935467")
        );
        assert_eq!(slug("  ---  "), "");
        assert_eq!(slug("Hello, World!"), "hello-world");
        assert!(album_link("us", "  ", "Title").is_none());
        assert!(song_link("us", " ", "Title", Some("1"), "Album", false).is_none());
        assert!(artist_link("us", "", "Name").is_none());
        assert!(playlist_link("zz", "", "Mix").is_none());
    }

    #[test]
    fn storefront_and_ids_stay_on_the_path() {
        assert_eq!(storefront(" GB "), "gb");
        assert_eq!(storefront(""), "us");
        assert_eq!(storefront("usa"), "us");
        assert_eq!(storefront("../"), "us");
        assert_eq!(
            song_link("us", "1&x", "A", Some("9/2"), "B", false).as_deref(),
            Some("https://music.apple.com/us/album/b/9%2F2?i=1%26x")
        );
    }
}
