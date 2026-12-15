//! Sidebar playlist pinning, reordering, and per-playlist custom track order.

use std::collections::{HashMap, HashSet, VecDeque};

use lyra_core::{Playlist, Track};

use super::{Load, Lyra};

/// Sidebar context menu for one playlist, anchored to a row or its "…" button.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistMenu {
    pub id: String,
    pub anchor: String,
}

/// A sidebar playlist row being dragged within its section (pins, or the unpinned list).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistDrag {
    pub id: String,
    pub origin: i32,
    pub applied: i32,
    pub dy: f32,
}

/// Apple-managed Favourite/Favorite Songs: library flag plus either spelling. Not a user playlist.
pub fn is_favorite_songs(p: &Playlist) -> bool {
    if !p.is_library {
        return false;
    }
    let title = p.title.trim();
    title.eq_ignore_ascii_case("Favorite Songs") || title.eq_ignore_ascii_case("Favourite Songs")
}

/// Puts `tracks` in a saved order of ids. Each id claims the next unclaimed copy of that song,
/// so duplicates keep their places; songs added since go last in Apple's order, and songs
/// removed since drop out.
pub fn apply_track_order(tracks: Vec<Track>, order: &[String]) -> Vec<Track> {
    if order.is_empty() || tracks.len() <= 1 {
        return tracks;
    }
    let mut rest: Vec<Option<Track>> = tracks.into_iter().map(Some).collect();
    let mut positions: HashMap<&str, VecDeque<usize>> = HashMap::with_capacity(rest.len());
    for (i, slot) in rest.iter().enumerate() {
        if let Some(t) = slot {
            positions.entry(t.id.as_str()).or_default().push_back(i);
        }
    }
    let mut out = Vec::with_capacity(rest.len());
    let mut claimed: Vec<usize> = Vec::with_capacity(order.len().min(rest.len()));
    for id in order {
        if let Some(queue) = positions.get_mut(id.as_str())
            && let Some(idx) = queue.pop_front()
        {
            claimed.push(idx);
        }
    }
    drop(positions);
    for idx in claimed {
        if let Some(t) = rest[idx].take() {
            out.push(t);
        }
    }
    out.extend(rest.into_iter().flatten());
    out
}

fn shift_id(ids: &mut Vec<String>, id: &str, delta: i32) -> bool {
    let Some(from) = ids.iter().position(|p| p == id) else {
        return false;
    };
    let to = (from as i32 + delta).clamp(0, ids.len() as i32 - 1) as usize;
    if from == to {
        return false;
    }
    let item = ids.remove(from);
    ids.insert(to, item);
    true
}

impl Lyra {
    // ── Playlist order ──────────────────────────────────────────────────────

    /// Whether Lyra lets you reorder playlist `id`: your own library playlists, not Apple's
    /// catalogue playlists or Favourite Songs, which Apple keeps in its own order.
    pub fn can_reorder(&self, id: &str) -> bool {
        self.playlists
            .get(id)
            .and_then(Load::ready)
            .is_some_and(|p| p.is_library && !is_favorite_songs(p) && p.tracks.len() > 1)
    }

    pub fn has_custom_order(&self, id: &str) -> bool {
        self.track_order.contains_key(id)
    }

    /// Moves row `from` of playlist `id` to row `to` and remembers the new order. Playing the
    /// playlist follows it.
    pub fn move_playlist_track(&mut self, id: &str, from: usize, to: usize) {
        if !self.can_reorder(id) {
            return;
        }
        let Some(Load::Ready(p)) = self.playlists.get_mut(id) else {
            return;
        };
        if from == to || from >= p.tracks.len() || to >= p.tracks.len() {
            return;
        }
        let t = p.tracks.remove(from);
        p.tracks.insert(to, t);
        let order = p.tracks.iter().map(|t| t.id.clone()).collect();
        self.track_order.insert(id.to_string(), order);
        self.save_soon();
    }

    /// Forgets Lyra's order for playlist `id` and reloads it in Apple Music's.
    pub fn reset_track_order(&mut self, id: &str) {
        if self.track_order.remove(id).is_some() {
            self.playlists.remove(id);
            self.load_playlist(id);
            self.save_soon();
        }
    }

    // ── Playlist pins and order ─────────────────────────────────────────────

    /// Whether `id` is in the Pins section. Stale ids stay pinned until unpinned.
    pub fn is_playlist_pinned(&self, id: &str) -> bool {
        self.pinned_playlists.iter().any(|p| p == id)
    }

    /// Pins `id` at the end of Pins, or unpins it. The detail "…" menu passes the playlist id.
    pub fn toggle_playlist_pin(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        if self.is_playlist_pinned(id) {
            self.pinned_playlists.retain(|p| p != id);
        } else {
            self.pinned_playlists.push(id.to_string());
        }
        self.save_soon();
    }

    /// Moves `id` by `delta` places in its section. Negative is up, positive is down.
    /// Pins move among pins; everything else moves in the unpinned order. Clamped.
    /// Unknown ids and a zero delta do nothing.
    pub fn move_playlist(&mut self, id: &str, delta: i32) {
        if delta == 0 || id.is_empty() {
            return;
        }
        if self.is_playlist_pinned(id) {
            if shift_id(&mut self.pinned_playlists, id, delta) {
                self.save_soon();
            }
            return;
        }
        let mut rest = self.rest_ids();
        if !rest.iter().any(|p| p == id) || !shift_id(&mut rest, id, delta) {
            return;
        }
        self.write_rest_order(&rest);
        self.save_soon();
    }

    /// Library playlists in sidebar order: pins first, then the user order, then any
    /// playlist not yet ordered. No id appears twice.
    pub fn ordered_playlists(&self) -> Vec<&Playlist> {
        let Some(list) = self.lib_playlists.ready() else {
            return Vec::new();
        };
        let mut by_id: HashMap<&str, &Playlist> = HashMap::with_capacity(list.len());
        for p in list {
            if !p.id.is_empty() {
                by_id.entry(p.id.as_str()).or_insert(p);
            }
        }
        let mut out = Vec::with_capacity(list.len());
        let mut seen: HashSet<&str> = HashSet::with_capacity(list.len());
        for id in &self.pinned_playlists {
            if let Some(&p) = by_id.get(id.as_str())
                && seen.insert(p.id.as_str())
            {
                out.push(p);
            }
        }
        for id in &self.playlist_order {
            if let Some(&p) = by_id.get(id.as_str())
                && seen.insert(p.id.as_str())
            {
                out.push(p);
            }
        }
        for p in list {
            if !p.id.is_empty() && seen.insert(p.id.as_str()) {
                out.push(p);
            }
        }
        out
    }

    /// Saved order, then library ids that are not in it yet.
    fn ordered_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        for id in &self.playlist_order {
            if !id.is_empty() && !out.iter().any(|p| p == id) {
                out.push(id.clone());
            }
        }
        if let Some(list) = self.lib_playlists.ready() {
            for p in list {
                if !p.id.is_empty() && !out.iter().any(|id| id == &p.id) {
                    out.push(p.id.clone());
                }
            }
        }
        out
    }

    fn rest_ids(&self) -> Vec<String> {
        self.ordered_ids()
            .into_iter()
            .filter(|id| !self.is_playlist_pinned(id))
            .collect()
    }

    /// Writes the unpinned sequence back into `playlist_order`, keeping pin slots.
    fn write_rest_order(&mut self, rest: &[String]) {
        let mut rest_iter = rest.iter();
        let mut next = Vec::new();
        let mut placed = HashSet::new();
        for id in &self.playlist_order {
            if self.is_playlist_pinned(id) {
                if placed.insert(id.clone()) {
                    next.push(id.clone());
                }
            } else if let Some(id) = rest_iter.next()
                && placed.insert(id.clone())
            {
                next.push(id.clone());
            }
        }
        for id in rest_iter {
            if placed.insert(id.clone()) {
                next.push(id.clone());
            }
        }
        for id in &self.pinned_playlists {
            if placed.insert(id.clone()) {
                next.push(id.clone());
            }
        }
        self.playlist_order = next;
    }
}

#[cfg(test)]
mod tests {
    use lyra_core::{Playlist, Track};

    use super::*;
    use crate::app::Saved;
    use crate::backend::Backend;

    fn track(id: &str, title: &str) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            ..Default::default()
        }
    }

    #[test]
    fn saved_order_keeps_duplicates_and_follows_refreshes() {
        let order: Vec<String> = ["c", "a", "gone", "a"].map(String::from).into();
        let fresh = vec![
            track("a", "first"),
            track("b", "new"),
            track("a", "second"),
            track("c", ""),
        ];
        let out = apply_track_order(fresh, &order);
        let got: Vec<_> = out
            .iter()
            .map(|t| (t.id.as_str(), t.title.as_str()))
            .collect();
        assert_eq!(
            got,
            [("c", ""), ("a", "first"), ("a", "second"), ("b", "new")]
        );
    }

    #[test]
    fn reorder_only_touches_your_playlists_and_drives_playback() {
        let mut s = Lyra::new(Backend::mock(), Saved::default());
        s.sync = true;
        let mut mine = Playlist {
            id: "p.mine".into(),
            is_library: true,
            tracks: vec![track("1", ""), track("2", ""), track("1", "")],
            ..Default::default()
        };
        s.playlists
            .insert(mine.id.clone(), Load::Ready(mine.clone()));
        s.move_playlist_track("p.mine", 0, 2);
        let ids = |s: &Lyra, id: &str| -> Vec<String> {
            s.playlists[id]
                .ready()
                .unwrap()
                .tracks
                .iter()
                .map(|t| t.id.clone())
                .collect()
        };
        assert_eq!(ids(&s, "p.mine"), ["2", "1", "1"]);
        assert_eq!(s.track_order["p.mine"], ["2", "1", "1"]);

        mine.id = "p.fav".into();
        mine.title = "Favourite Songs".into();
        s.playlists
            .insert(mine.id.clone(), Load::Ready(mine.clone()));
        s.move_playlist_track("p.fav", 0, 2);
        assert_eq!(ids(&s, "p.fav"), ["1", "2", "1"]);
        assert!(!s.has_custom_order("p.fav"));
    }

    fn sample_playlist(id: &str, title: &str) -> Playlist {
        Playlist {
            id: id.into(),
            title: title.into(),
            is_library: true,
            ..Playlist::default()
        }
    }

    fn with_playlists(titles: &[(&str, &str)]) -> Lyra {
        let mut s = Lyra::new(Backend::mock(), Saved::default());
        s.sync = true;
        s.lib_playlists = Load::Ready(
            titles
                .iter()
                .map(|(id, title)| sample_playlist(id, title))
                .collect(),
        );
        s
    }

    fn ids(s: &Lyra) -> Vec<&str> {
        s.ordered_playlists()
            .iter()
            .map(|p| p.id.as_str())
            .collect()
    }

    #[test]
    fn pins_lead_and_are_not_duplicated() {
        let mut s = with_playlists(&[
            ("a", "Alpha"),
            ("b", "Beta"),
            ("c", "Gamma"),
            ("fav", "Favorite Songs"),
        ]);
        s.toggle_playlist_pin("b");
        s.toggle_playlist_pin("fav");
        assert!(s.is_playlist_pinned("fav"));
        assert_eq!(ids(&s), ["b", "fav", "a", "c"]);
        s.toggle_playlist_pin("b");
        assert!(!s.is_playlist_pinned("b"));
        assert_eq!(ids(&s), ["fav", "a", "b", "c"]);
        s.toggle_playlist_pin("");
        assert_eq!(s.pinned_playlists, ["fav"]);
    }

    #[test]
    fn move_playlist_reorders_within_its_section_and_clamps() {
        let mut s = with_playlists(&[("a", "Alpha"), ("b", "Beta"), ("c", "Gamma")]);
        s.move_playlist("c", -1);
        assert_eq!(ids(&s), ["a", "c", "b"]);
        s.move_playlist("a", -4);
        assert_eq!(ids(&s), ["a", "c", "b"]);
        s.move_playlist("missing", 1);
        s.move_playlist("b", 0);
        assert_eq!(ids(&s), ["a", "c", "b"]);

        s.toggle_playlist_pin("a");
        s.toggle_playlist_pin("c");
        s.move_playlist("a", 1);
        assert_eq!(s.pinned_playlists, ["c", "a"]);
        assert_eq!(ids(&s), ["c", "a", "b"]);
        s.move_playlist("c", -1);
        assert_eq!(s.pinned_playlists, ["c", "a"]);
    }

    #[test]
    fn saved_order_survives_a_restart_and_new_playlists_append() {
        let saved = Saved {
            pinned_playlists: vec!["b".into()],
            playlist_order: vec!["c".into(), "a".into()],
            ..Saved::default()
        };
        let json = serde_json::to_string(&saved).unwrap();
        let back: Saved = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pinned_playlists, ["b"]);
        assert_eq!(back.playlist_order, ["c", "a"]);
        let bare: Saved = serde_json::from_str("{}").unwrap();
        assert!(bare.pinned_playlists.is_empty());
        assert!(bare.playlist_order.is_empty());

        let mut s = Lyra::new(Backend::mock(), saved);
        s.sync = true;
        s.lib_playlists = Load::Ready(vec![
            sample_playlist("a", "Alpha"),
            sample_playlist("b", "Beta"),
            sample_playlist("c", "Gamma"),
            sample_playlist("d", "Delta"),
        ]);
        assert!(s.is_playlist_pinned("b"));
        assert_eq!(ids(&s), ["b", "c", "a", "d"]);
    }
}
