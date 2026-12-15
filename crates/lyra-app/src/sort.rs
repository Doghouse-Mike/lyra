//! Client-side library ordering and filtering.
//!
//! Apple documents no sort parameter on the library collection calls — only `include`,
//! `l`, `limit` and `offset`:
//! - <https://developer.apple.com/documentation/applemusicapi/get-all-library-albums>
//! - <https://developer.apple.com/documentation/applemusicapi/get-all-library-songs>
//! - <https://developer.apple.com/documentation/applemusicapi/get-all-library-artists>
//!
//! Comparisons follow the Music app: case- and diacritic-insensitive, and a leading
//! article (`The `, `A `, `An `) is ignored so "The Beatles" sorts with B.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::sync::Arc;

use lyra_core::{Album, Artist, Track};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlbumSort {
    #[default]
    Title,
    Artist,
    RecentlyAdded,
    ReleaseDate,
}

impl AlbumSort {
    pub fn label(self) -> &'static str {
        match self {
            AlbumSort::Title => "Title",
            AlbumSort::Artist => "Artist",
            AlbumSort::RecentlyAdded => "Recently Added",
            AlbumSort::ReleaseDate => "Release Date",
        }
    }

    /// Dates start newest-first, the way Music opens Recently Added.
    pub fn starts_descending(self) -> bool {
        matches!(self, AlbumSort::RecentlyAdded)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SongSort {
    #[default]
    Title,
    Artist,
    Album,
    Duration,
    DateAdded,
}

impl SongSort {
    pub fn label(self) -> &'static str {
        match self {
            SongSort::Title => "Title",
            SongSort::Artist => "Artist",
            SongSort::Album => "Album",
            SongSort::Duration => "Duration",
            SongSort::DateAdded => "Date Added",
        }
    }

    pub fn starts_descending(self) -> bool {
        matches!(self, SongSort::DateAdded)
    }
}

/// Library artists are alphabetical. Direction flips the same name key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtistSort {
    #[default]
    Name,
}

impl ArtistSort {
    pub fn label(self) -> &'static str {
        match self {
            ArtistSort::Name => "Name",
        }
    }
}

/// Persisted library sort. Missing fields (and a missing object in older prefs) stay
/// at these defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySort {
    pub albums: AlbumSort,
    pub songs: SongSort,
    pub artists: ArtistSort,
    pub albums_desc: bool,
    pub songs_desc: bool,
    pub artists_desc: bool,
}

#[cfg(test)]
pub fn prepare_albums(albums: &[Album], sort: AlbumSort, desc: bool, query: &str) -> Vec<Album> {
    prepare_album_indices(albums, sort, desc, query)
        .into_iter()
        .map(|i| albums[i].clone())
        .collect()
}

#[cfg(test)]
pub fn prepare_tracks(tracks: &[Track], sort: SongSort, desc: bool, query: &str) -> Vec<Track> {
    prepare_track_indices(tracks, sort, desc, query)
        .into_iter()
        .map(|i| tracks[i].clone())
        .collect()
}

#[cfg(test)]
pub fn prepare_artists(
    artists: &[Artist],
    sort: ArtistSort,
    desc: bool,
    query: &str,
) -> Vec<Artist> {
    prepare_artist_indices(artists, sort, desc, query)
        .into_iter()
        .map(|i| artists[i].clone())
        .collect()
}

/// Returns filtered and sorted indices into `albums` without cloning any `Album`.
pub fn prepare_album_indices(
    albums: &[Album],
    sort: AlbumSort,
    desc: bool,
    query: &str,
) -> Vec<usize> {
    let q = FoldedQuery::new(query);
    let mut indices: Vec<usize> = (0..albums.len())
        .filter(|&i| q.matches_any(&[&albums[i].title, &albums[i].artist]))
        .collect();
    sort_album_indices(&mut indices, albums, sort, desc);
    indices
}

/// Returns filtered and sorted indices into `tracks` without cloning any `Track`.
pub fn prepare_track_indices(
    tracks: &[Track],
    sort: SongSort,
    desc: bool,
    query: &str,
) -> Vec<usize> {
    let q = FoldedQuery::new(query);
    let mut indices: Vec<usize> = (0..tracks.len())
        .filter(|&i| q.matches_any(&[&tracks[i].title, &tracks[i].artist, &tracks[i].album]))
        .collect();
    sort_track_indices(&mut indices, tracks, sort, desc);
    indices
}

/// Returns filtered and sorted indices into `artists` without cloning any `Artist`.
pub fn prepare_artist_indices(
    artists: &[Artist],
    sort: ArtistSort,
    desc: bool,
    query: &str,
) -> Vec<usize> {
    let q = FoldedQuery::new(query);
    let mut indices: Vec<usize> = (0..artists.len())
        .filter(|&i| q.matches_any(&[&artists[i].name]))
        .collect();
    sort_artist_indices(&mut indices, artists, sort, desc);
    indices
}

#[cfg(test)]
pub fn sort_albums(albums: &mut [Album], sort: AlbumSort, desc: bool) {
    let mut order: Vec<usize> = (0..albums.len()).collect();
    sort_album_indices(&mut order, albums, sort, desc);
    apply_permutation(albums, &mut order);
}

#[cfg(test)]
pub fn sort_tracks(tracks: &mut [Track], sort: SongSort, desc: bool) {
    let mut order: Vec<usize> = (0..tracks.len()).collect();
    sort_track_indices(&mut order, tracks, sort, desc);
    apply_permutation(tracks, &mut order);
}

pub fn sort_artists(artists: &mut [Artist], sort: ArtistSort, desc: bool) {
    let mut order: Vec<usize> = (0..artists.len()).collect();
    sort_artist_indices(&mut order, artists, sort, desc);
    apply_permutation(artists, &mut order);
}

/// Reorders `slice` in-place so the new `slice[i]` is the old `slice[order[i]]`.
fn apply_permutation<T>(slice: &mut [T], order: &mut [usize]) {
    for i in 0..order.len() {
        let mut cur = i;
        while order[cur] != i {
            let next = order[cur];
            slice.swap(cur, next);
            order[cur] = cur;
            cur = next;
        }
        order[cur] = cur;
    }
}

fn sort_album_indices(indices: &mut [usize], albums: &[Album], sort: AlbumSort, desc: bool) {
    match sort {
        AlbumSort::Title => {
            let mut keyed: Vec<(usize, String)> = indices
                .iter()
                .map(|&i| (i, music_sort_key(&albums[i].title)))
                .collect();
            keyed.sort_by(|a, b| orient(a.1.cmp(&b.1), desc));
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
        AlbumSort::Artist => {
            let mut keyed: Vec<(usize, String)> = indices
                .iter()
                .map(|&i| (i, music_sort_key(&albums[i].artist)))
                .collect();
            keyed.sort_by(|a, b| {
                orient(a.1.cmp(&b.1), desc)
                    .then_with(|| cmp_text(&albums[a.0].title, &albums[b.0].title, false))
            });
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
        AlbumSort::RecentlyAdded => {
            indices.sort_by(|&a, &b| {
                cmp_date(
                    albums[a].date_added.as_deref(),
                    albums[b].date_added.as_deref(),
                    desc,
                )
                .then_with(|| cmp_text(&albums[a].title, &albums[b].title, false))
            });
        }
        AlbumSort::ReleaseDate => {
            let mut keyed: Vec<(usize, Option<Cow<'_, str>>)> = indices
                .iter()
                .map(|&i| (i, release_key(&albums[i])))
                .collect();
            keyed.sort_by(|a, b| {
                cmp_date(a.1.as_deref(), b.1.as_deref(), desc)
                    .then_with(|| cmp_text(&albums[a.0].title, &albums[b.0].title, false))
            });
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
    }
}

fn sort_track_indices(indices: &mut [usize], tracks: &[Track], sort: SongSort, desc: bool) {
    match sort {
        SongSort::Title => {
            let mut keyed: Vec<(usize, String)> = indices
                .iter()
                .map(|&i| (i, music_sort_key(&tracks[i].title)))
                .collect();
            keyed.sort_by(|a, b| orient(a.1.cmp(&b.1), desc));
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
        SongSort::Artist => {
            let mut keyed: Vec<(usize, String)> = indices
                .iter()
                .map(|&i| (i, music_sort_key(&tracks[i].artist)))
                .collect();
            keyed.sort_by(|a, b| {
                orient(a.1.cmp(&b.1), desc)
                    .then_with(|| cmp_text(&tracks[a.0].title, &tracks[b.0].title, false))
            });
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
        SongSort::Album => {
            let mut keyed: Vec<(usize, String)> = indices
                .iter()
                .map(|&i| (i, music_sort_key(&tracks[i].album)))
                .collect();
            keyed.sort_by(|a, b| {
                orient(a.1.cmp(&b.1), desc)
                    .then_with(|| cmp_text(&tracks[a.0].title, &tracks[b.0].title, false))
            });
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
        SongSort::Duration => {
            indices.sort_by(|&a, &b| {
                orient(tracks[a].duration_ms.cmp(&tracks[b].duration_ms), desc)
                    .then_with(|| cmp_text(&tracks[a].title, &tracks[b].title, false))
            });
        }
        SongSort::DateAdded => {
            indices.sort_by(|&a, &b| {
                cmp_date(
                    tracks[a].date_added.as_deref(),
                    tracks[b].date_added.as_deref(),
                    desc,
                )
                .then_with(|| cmp_text(&tracks[a].title, &tracks[b].title, false))
            });
        }
    }
}

fn sort_artist_indices(indices: &mut [usize], artists: &[Artist], sort: ArtistSort, desc: bool) {
    match sort {
        ArtistSort::Name => {
            let mut keyed: Vec<(usize, String)> = indices
                .iter()
                .map(|&i| (i, music_sort_key(&artists[i].name)))
                .collect();
            keyed.sort_by(|a, b| orient(a.1.cmp(&b.1), desc));
            for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
                *dst = idx;
            }
        }
    }
}

/// Per-window cache of sorted/filtered library indices so unchanged views do O(1) work per frame.
/// A slot is reused while the slice keeps its address, length and end ids, so call
/// [`clear`](Self::clear) whenever a library list is replaced: a new list can land at the old
/// one's address with the same ends and a different middle.
#[derive(Default)]
pub struct LibraryViewCache {
    albums: Option<MemoSlot<AlbumSort>>,
    songs: Option<MemoSlot<SongSort>>,
    artists: Option<MemoSlot<ArtistSort>>,
}

struct SliceStamp<'a> {
    ptr: usize,
    len: usize,
    first_id: &'a str,
    last_id: &'a str,
}

struct MemoSlot<S> {
    ptr: usize,
    len: usize,
    first_id: String,
    last_id: String,
    sort: S,
    desc: bool,
    query: String,
    indices: Arc<[usize]>,
}

impl<S: Copy + Eq> MemoSlot<S> {
    fn matches(&self, stamp: &SliceStamp<'_>, sort: S, desc: bool, query: &str) -> bool {
        self.ptr == stamp.ptr
            && self.len == stamp.len
            && self.sort == sort
            && self.desc == desc
            && self.query == query
            && self.first_id == stamp.first_id
            && self.last_id == stamp.last_id
    }

    fn store(
        stamp: &SliceStamp<'_>,
        sort: S,
        desc: bool,
        query: &str,
        indices: Arc<[usize]>,
    ) -> Self {
        Self {
            ptr: stamp.ptr,
            len: stamp.len,
            first_id: stamp.first_id.to_string(),
            last_id: stamp.last_id.to_string(),
            sort,
            desc,
            query: query.to_string(),
            indices,
        }
    }
}

impl LibraryViewCache {
    /// Forgets every cached view; the next frame sorts again.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn albums(
        &mut self,
        albums: &[Album],
        sort: AlbumSort,
        desc: bool,
        query: &str,
    ) -> Arc<[usize]> {
        let stamp = SliceStamp {
            ptr: albums.as_ptr() as usize,
            len: albums.len(),
            first_id: albums.first().map_or("", |a| a.id.as_str()),
            last_id: albums.last().map_or("", |a| a.id.as_str()),
        };
        if let Some(slot) = &self.albums
            && slot.matches(&stamp, sort, desc, query)
        {
            return Arc::clone(&slot.indices);
        }
        let indices: Arc<[usize]> = prepare_album_indices(albums, sort, desc, query).into();
        self.albums = Some(MemoSlot::store(
            &stamp,
            sort,
            desc,
            query,
            Arc::clone(&indices),
        ));
        indices
    }

    pub fn tracks(
        &mut self,
        tracks: &[Track],
        sort: SongSort,
        desc: bool,
        query: &str,
    ) -> Arc<[usize]> {
        let stamp = SliceStamp {
            ptr: tracks.as_ptr() as usize,
            len: tracks.len(),
            first_id: tracks.first().map_or("", |t| t.id.as_str()),
            last_id: tracks.last().map_or("", |t| t.id.as_str()),
        };
        if let Some(slot) = &self.songs
            && slot.matches(&stamp, sort, desc, query)
        {
            return Arc::clone(&slot.indices);
        }
        let indices: Arc<[usize]> = prepare_track_indices(tracks, sort, desc, query).into();
        self.songs = Some(MemoSlot::store(
            &stamp,
            sort,
            desc,
            query,
            Arc::clone(&indices),
        ));
        indices
    }

    pub fn artists(
        &mut self,
        artists: &[Artist],
        sort: ArtistSort,
        desc: bool,
        query: &str,
    ) -> Arc<[usize]> {
        let stamp = SliceStamp {
            ptr: artists.as_ptr() as usize,
            len: artists.len(),
            first_id: artists.first().map_or("", |a| a.id.as_str()),
            last_id: artists.last().map_or("", |a| a.id.as_str()),
        };
        if let Some(slot) = &self.artists
            && slot.matches(&stamp, sort, desc, query)
        {
            return Arc::clone(&slot.indices);
        }
        let indices: Arc<[usize]> = prepare_artist_indices(artists, sort, desc, query).into();
        self.artists = Some(MemoSlot::store(
            &stamp,
            sort,
            desc,
            query,
            Arc::clone(&indices),
        ));
        indices
    }
}

#[cfg(test)]
pub fn album_matches(album: &Album, query: &str) -> bool {
    FoldedQuery::new(query).matches_any(&[&album.title, &album.artist])
}

#[cfg(test)]
pub fn track_matches(track: &Track, query: &str) -> bool {
    FoldedQuery::new(query).matches_any(&[&track.title, &track.artist, &track.album])
}

/// Section index letter after article and diacritic folding. Digits and symbols are `#`.
pub fn section_letter(name: &str) -> String {
    let key = music_sort_key(name);
    match key.chars().find(|c| c.is_ascii_alphanumeric()) {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
        Some(_) => "#".into(),
        None => "#".into(),
    }
}

/// Sort key: articles stripped, case and diacritics folded.
pub fn music_sort_key(value: &str) -> String {
    music_fold(strip_article(value.trim()))
}

/// Filter key: case and diacritics folded. Articles stay, so typing "the" still hits them.
pub fn music_fold(value: &str) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        push_folded(&mut out, ch);
    }
    out
}

/// Pre-folded search query so filtering an entire library folds the needle once.
struct FoldedQuery {
    folded: String,
    ascii: bool,
}

impl FoldedQuery {
    fn new(query: &str) -> Self {
        let folded = music_fold(query.trim());
        let ascii = folded.is_ascii();
        Self { folded, ascii }
    }

    fn matches_any(&self, fields: &[&str]) -> bool {
        if self.folded.is_empty() {
            return true;
        }
        if self.ascii {
            let needle = self.folded.as_bytes();
            return fields.iter().any(|field| {
                if field.is_ascii() {
                    ascii_contains_ci(field.as_bytes(), needle)
                } else {
                    music_fold(field).contains(&self.folded)
                }
            });
        }
        fields
            .iter()
            .any(|field| music_fold(field).contains(&self.folded))
    }
}

/// Zero-allocation case-insensitive ASCII substring check where `needle` is already lowercase.
fn ascii_contains_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.len() > haystack.len() {
        return false;
    }
    let first = needle[0];
    let limit = haystack.len() - needle.len();
    for i in 0..=limit {
        if haystack[i].to_ascii_lowercase() == first
            && haystack[i + 1..i + needle.len()]
                .iter()
                .zip(&needle[1..])
                .all(|(h, &n)| h.to_ascii_lowercase() == n)
        {
            return true;
        }
    }
    false
}

fn strip_article(value: &str) -> &str {
    let bytes = value.as_bytes();
    for prefix in [b"the ".as_slice(), b"a ", b"an "] {
        if bytes.len() > prefix.len() && bytes[..prefix.len()].eq_ignore_ascii_case(prefix) {
            return &value[prefix.len()..];
        }
    }
    value
}

fn push_folded(out: &mut String, c: char) {
    if ('\u{0300}'..='\u{036F}').contains(&c) {
        return;
    }
    match c {
        'Æ' | 'æ' => out.push_str("ae"),
        'Œ' | 'œ' => out.push_str("oe"),
        'ß' => out.push_str("ss"),
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => {
            out.push('a')
        }
        'Ç' | 'ç' => out.push('c'),
        'È' | 'É' | 'Ê' | 'Ë' | 'è' | 'é' | 'ê' | 'ë' => out.push('e'),
        'Ì' | 'Í' | 'Î' | 'Ï' | 'ì' | 'í' | 'î' | 'ï' => out.push('i'),
        'Ð' | 'ð' => out.push('d'),
        'Ñ' | 'ñ' => out.push('n'),
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => {
            out.push('o')
        }
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
        'Ý' | 'Ÿ' | 'ý' | 'ÿ' => out.push('y'),
        'Þ' | 'þ' => out.push('t'),
        'Ł' | 'ł' => out.push('l'),
        other => {
            for lower in other.to_lowercase() {
                out.push(lower);
            }
        }
    }
}

fn cmp_text(a: &str, b: &str, desc: bool) -> Ordering {
    orient(music_sort_key(a).cmp(&music_sort_key(b)), desc)
}

/// ISO-8601 strings sort lexicographically. A missing date stays last in either direction.
fn cmp_date(a: Option<&str>, b: Option<&str>, desc: bool) -> Ordering {
    match (nonempty(a), nonempty(b)) {
        (Some(a), Some(b)) => orient(a.cmp(b), desc),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.is_empty())
}

fn release_key(album: &Album) -> Option<Cow<'_, str>> {
    if let Some(date) = album
        .release_date
        .as_deref()
        .filter(|date| !date.is_empty())
    {
        return Some(Cow::Borrowed(date));
    }
    album
        .release_year
        .filter(|year| *year > 0)
        .map(|year| Cow::Owned(format!("{year:04}-00-00")))
}

fn orient(order: Ordering, desc: bool) -> Ordering {
    if desc { order.reverse() } else { order }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(
        title: &str,
        artist: &str,
        album: &str,
        duration_ms: u64,
        added: Option<&str>,
    ) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            duration_ms,
            date_added: added.map(str::to_string),
            ..Track::default()
        }
    }

    fn album(title: &str, artist: &str, release: Option<&str>, added: Option<&str>) -> Album {
        Album {
            title: title.into(),
            artist: artist.into(),
            release_date: release.map(str::to_string),
            date_added: added.map(str::to_string),
            ..Album::default()
        }
    }

    #[test]
    fn sort_ignores_case_diacritics_and_english_articles() {
        assert_eq!(music_sort_key("The Beatles"), music_sort_key("beatles"));
        assert_eq!(
            music_sort_key("A Tribe Called Quest"),
            music_sort_key("tribe called quest")
        );
        assert_eq!(music_sort_key("An Echo"), music_sort_key("echo"));
        assert_eq!(
            music_sort_key("THE SATELLITES"),
            music_sort_key("satellites")
        );
        assert_eq!(music_sort_key("The"), "the");
        assert_eq!(music_sort_key("A"), "a");
        assert_eq!(music_sort_key("Another"), "another");
        assert_eq!(music_sort_key("NAÏVE"), music_sort_key("naive"));
        assert_eq!(music_sort_key("Björk"), "bjork");
        assert_eq!(music_sort_key("Édith Piaf"), "edith piaf");

        assert_eq!(section_letter("The Satellites"), "S");
        assert_eq!(section_letter("Édith Piaf"), "E");
        assert_eq!(section_letter("10cc"), "#");
        assert_eq!(section_letter("Æon"), "A");

        let mut names = ["The Satellites", "Sable", "Édith Piaf", "björk"];
        names.sort_by_key(|name| music_sort_key(name));
        assert_eq!(names, ["björk", "Édith Piaf", "Sable", "The Satellites"]);
    }

    #[test]
    fn song_sort_and_filter() {
        let tracks = vec![
            track(
                "The Zephyr",
                "Édith",
                "Album",
                100,
                Some("2020-01-01T00:00:00Z"),
            ),
            track("alpha", "björk", "Naïve", 300, None),
            track(
                "Alpha",
                "Aurelie",
                "the Glow",
                200,
                Some("2024-05-01T00:00:00Z"),
            ),
        ];

        let mut by_title = tracks.clone();
        sort_tracks(&mut by_title, SongSort::Title, false);
        assert_eq!(
            by_title
                .iter()
                .map(|t| t.title.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "Alpha", "The Zephyr"]
        );

        let mut by_artist = tracks.clone();
        sort_tracks(&mut by_artist, SongSort::Artist, false);
        assert_eq!(
            by_artist
                .iter()
                .map(|t| t.artist.as_str())
                .collect::<Vec<_>>(),
            ["Aurelie", "björk", "Édith"]
        );

        let mut by_album = tracks.clone();
        sort_tracks(&mut by_album, SongSort::Album, false);
        assert_eq!(
            by_album
                .iter()
                .map(|t| t.album.as_str())
                .collect::<Vec<_>>(),
            ["Album", "the Glow", "Naïve"]
        );

        let mut by_time = tracks.clone();
        sort_tracks(&mut by_time, SongSort::Duration, true);
        assert_eq!(
            by_time.iter().map(|t| t.duration_ms).collect::<Vec<_>>(),
            [300, 200, 100]
        );

        let mut by_added = tracks.clone();
        sort_tracks(&mut by_added, SongSort::DateAdded, true);
        assert_eq!(
            by_added
                .iter()
                .map(|t| t.date_added.as_deref())
                .collect::<Vec<_>>(),
            [
                Some("2024-05-01T00:00:00Z"),
                Some("2020-01-01T00:00:00Z"),
                None
            ]
        );
        sort_tracks(&mut by_added, SongSort::DateAdded, false);
        assert_eq!(
            by_added[0].date_added.as_deref(),
            Some("2020-01-01T00:00:00Z")
        );
        assert!(by_added[2].date_added.is_none());

        assert!(track_matches(&tracks[1], "naive"));
        assert!(track_matches(&tracks[0], "the"));
        assert!(!track_matches(&tracks[2], "edith"));
        assert!(track_matches(&tracks[0], "edith"));
        assert!(track_matches(&tracks[2], "  GLOW "));
        assert!(track_matches(&tracks[0], "   "));
        let filtered = prepare_tracks(&tracks, SongSort::Title, false, "bjork");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].artist, "björk");
    }

    #[test]
    fn album_sort_uses_added_and_release_dates() {
        let albums = vec![
            album(
                "Midnight",
                "Neon",
                Some("2026-06-15"),
                Some("2024-01-01T00:00:00Z"),
            ),
            album("Glass", "Aurelie", Some("1999-03-02"), None),
            album("Zebra", "Sable", None, Some("2025-08-01T00:00:00Z")),
        ];
        let mut recent = albums.clone();
        sort_albums(&mut recent, AlbumSort::RecentlyAdded, true);
        assert_eq!(
            recent.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(),
            ["Zebra", "Midnight", "Glass"]
        );
        let mut released = albums.clone();
        sort_albums(&mut released, AlbumSort::ReleaseDate, false);
        assert_eq!(released[0].title, "Glass");
        assert_eq!(released[1].title, "Midnight");
        assert!(album_matches(&albums[0], "NEON"));
        assert!(!album_matches(&albums[1], "midnight"));

        let year_only = Album {
            title: "Early".into(),
            release_year: Some(1990),
            ..Album::default()
        };
        let dated = album("Later", "A", Some("2001-01-01"), None);
        let mut pair = vec![dated, year_only];
        sort_albums(&mut pair, AlbumSort::ReleaseDate, false);
        assert_eq!(pair[0].title, "Early");
    }

    #[test]
    fn artist_sort_and_filter_follow_the_name_key() {
        let artists = vec![
            Artist {
                name: "The Satellites".into(),
                ..Artist::default()
            },
            Artist {
                name: "Sable".into(),
                ..Artist::default()
            },
            Artist {
                name: "Édith Piaf".into(),
                ..Artist::default()
            },
        ];
        let shown = prepare_artists(&artists, ArtistSort::Name, false, "");
        assert_eq!(
            shown.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["Édith Piaf", "Sable", "The Satellites"]
        );
        assert_eq!(section_letter(&shown[2].name), "S");
        let filtered = prepare_artists(&artists, ArtistSort::Name, false, "edith");
        assert_eq!(filtered.len(), 1);
        assert!(prepare_artists(&artists, ArtistSort::Name, false, "satellites").len() == 1);
    }

    #[test]
    fn library_sort_defaults_round_trip() {
        let defaults = LibrarySort::default();
        assert_eq!(defaults.albums, AlbumSort::Title);
        assert_eq!(defaults.songs, SongSort::Title);
        assert_eq!(defaults.artists, ArtistSort::Name);
        assert!(!defaults.albums_desc && !defaults.songs_desc && !defaults.artists_desc);
        assert!(AlbumSort::RecentlyAdded.starts_descending());
        assert!(SongSort::DateAdded.starts_descending());
        assert!(!SongSort::Title.starts_descending());

        let bare: LibrarySort = serde_json::from_str("{}").unwrap();
        assert_eq!(bare, defaults);
        let stored = LibrarySort {
            songs: SongSort::Artist,
            songs_desc: true,
            ..LibrarySort::default()
        };
        let json = serde_json::to_string(&stored).unwrap();
        assert!(json.contains("artist"));
        assert_eq!(serde_json::from_str::<LibrarySort>(&json).unwrap(), stored);
    }

    #[test]
    fn library_view_cache_reuses_and_invalidates_indices() {
        let mut albums = vec![
            Album {
                id: "1".into(),
                ..album("Zebra", "A", None, None)
            },
            Album {
                id: "2".into(),
                ..album("Alpha", "B", None, None)
            },
        ];
        assert_eq!(
            prepare_albums(&albums, AlbumSort::Title, false, "")
                .iter()
                .map(|a| a.title.as_str())
                .collect::<Vec<_>>(),
            ["Alpha", "Zebra"]
        );
        let mut cache = LibraryViewCache::default();
        let a = cache.albums(&albums, AlbumSort::Title, false, "");
        let b = cache.albums(&albums, AlbumSort::Title, false, "");
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(&*a, &[1, 0]);
        let c = cache.albums(&albums, AlbumSort::Title, true, "");
        assert_eq!(&*c, &[0, 1]);
        let d = cache.albums(&albums, AlbumSort::Title, false, "alp");
        assert_eq!(&*d, &[1]);

        // Same address, length and ends, new contents: only a clear shows them.
        albums[1].title = "Zulu".into();
        cache.clear();
        let e = cache.albums(&albums, AlbumSort::Title, false, "");
        assert_eq!(&*e, &[0, 1]);
    }
}
