//! Add to Playlist: user library playlists, newest first, with pins kept in
//! front. Playlists Apple marks `canEdit: false` stay in the list and do not
//! accept songs. Favorite Songs is one of those even when `canEdit` is missing
//! or true: it is Apple's own list.
//!
//! <https://developer.apple.com/documentation/applemusicapi/get-a-library-playlist>

use lyra_core::{Playlist, Track};
use rune::{Align, Color, Side, col, el, row, text};

use crate::app::Lyra;
use crate::theme::{self, Theme};

use super::kit::{Tint, glass};
use super::playlists::is_favorite_songs;

/// The in-app Add to Playlist menu and the songs it will append.
#[derive(Clone, Debug)]
pub struct AddPlaylistMenu {
    pub anchor: String,
    pub tracks: Vec<Track>,
}

pub struct AddRow {
    pub id: String,
    pub title: String,
    pub enabled: bool,
}

/// Whether songs can be appended. Favorite Songs is excluded by name as well
/// as by `canEdit`, and a row still waiting on create is not a real id yet.
pub fn can_add(playlist: &Playlist) -> bool {
    playlist.is_library
        && playlist.can_edit
        && !playlist.id.starts_with("pending-playlist-")
        && !is_favorite_songs(playlist)
}

/// "Add to New Playlist…" when several songs are going in, "New Playlist…" for one.
pub fn new_playlist_label(count: usize) -> &'static str {
    if count > 1 {
        "Add to New Playlist…"
    } else {
        "New Playlist…"
    }
}

/// Pins in pin order, then the other library playlists newest `dateAdded` first.
/// Playlists with no date stay in library order after the dated ones.
pub fn rows(s: &Lyra) -> Vec<AddRow> {
    let Some(list) = s.lib_playlists.ready() else {
        return Vec::new();
    };
    let mut indexed: Vec<(usize, &Playlist)> = list
        .iter()
        .enumerate()
        .filter(|(_, playlist)| playlist.is_library && !playlist.id.is_empty())
        .collect();
    indexed.sort_by(|(ia, a), (ib, b)| {
        let group = |playlist: &Playlist| {
            if s.is_playlist_pinned(&playlist.id) {
                0
            } else {
                1
            }
        };
        group(a).cmp(&group(b)).then_with(|| {
            if group(a) == 0 {
                let pin = |playlist: &Playlist| {
                    s.pinned_playlists
                        .iter()
                        .position(|id| id == &playlist.id)
                        .unwrap_or(usize::MAX)
                };
                pin(a).cmp(&pin(b))
            } else {
                b.date_added.cmp(&a.date_added).then_with(|| ia.cmp(ib))
            }
        })
    });
    indexed
        .into_iter()
        .map(|(_, playlist)| AddRow {
            id: playlist.id.clone(),
            title: playlist.title.clone(),
            enabled: can_add(playlist),
        })
        .collect()
}

/// The in-app menu. Native menus use the same rows as a submenu.
pub fn menu(s: &Lyra, open: &AddPlaylistMenu, t: Theme) -> rune::El {
    let label = new_playlist_label(open.tracks.len());
    let mut list = col()
        .key("add-pl-items")
        .w(260.0)
        .max_h(440.0)
        .px(5.0)
        .py(5.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(
            text("Add to Playlist")
                .key("add-pl-title")
                .font(theme::TINY)
                .color(t.text3)
                .px(10.0)
                .pt(4.0)
                .pb(6.0),
        );
    let tracks = open.tracks.clone();
    list = list.child(menu_row(
        "add-pl-new",
        label,
        true,
        t,
        move |s: &mut Lyra| {
            let tracks = tracks.clone();
            s.open_new_playlist(tracks);
        },
    ));
    let playlist_rows = rows(s);
    if !playlist_rows.is_empty() {
        list = list.child(
            el().key("add-pl-sep")
                .w_full()
                .pt(4.0)
                .pb(4.0)
                .px(8.0)
                .child(el().w_full().h(t.hair).fill(t.sep)),
        );
    }
    for row in playlist_rows {
        let id = row.id.clone();
        let tracks = open.tracks.clone();
        list = list.child(menu_row(
            &format!("add-pl-{}", row.id),
            &row.title,
            row.enabled,
            t,
            move |s: &mut Lyra| {
                let id = id.clone();
                let tracks = tracks.clone();
                s.add_playlist = None;
                s.add_tracks_to_playlist(&id, tracks);
            },
        ));
    }
    glass(
        list.key("add-pl").role("menu").label("Add to Playlist"),
        10.0,
        Tint::Panel,
        t,
    )
    .anchored(open.anchor.clone(), Side::Bottom, Align::End, 4.0)
    .modal(true, |s: &mut Lyra| s.close_add_playlist())
    .on_escape(|s: &mut Lyra, _| s.close_add_playlist())
}

fn menu_row(
    key: &str,
    title: &str,
    enabled: bool,
    t: Theme,
    on_press: impl Fn(&mut Lyra) + 'static,
) -> rune::El {
    let mut item = row()
        .key(key)
        .w_full()
        .h(28.0)
        .px(10.0)
        .radius(6.0)
        .center_y()
        .role("menuitem")
        .label(title)
        .focusable(enabled)
        .disabled(!enabled)
        .child(
            text(title)
                .font(theme::BODY)
                .color(if enabled { t.text } else { t.text3 })
                .group_color(Color::WHITE)
                .truncate(),
        );
    if enabled {
        item = item
            .hover_group()
            .hover(t.accent)
            .press(t.accent)
            .on_press(on_press);
    }
    item
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Load, Lyra, Saved};
    use crate::backend::Backend;
    use lyra_core::Playlist;

    fn playlist(id: &str, title: &str, can_edit: bool, date: Option<&str>) -> Playlist {
        Playlist {
            id: id.into(),
            title: title.into(),
            is_library: true,
            can_edit,
            date_added: date.map(str::to_string),
            ..Playlist::default()
        }
    }

    #[test]
    fn rows_pin_first_then_newest_and_disable_what_cannot_be_edited() {
        let mut lyra = Lyra::new(Backend::mock(), Saved::default());
        lyra.lib_playlists = Load::Ready(vec![
            playlist("old", "Older", true, Some("2024-01-01T00:00:00Z")),
            playlist("mine", "Mine", true, Some("2026-02-01T00:00:00Z")),
            playlist("chill", "Piano Chill", false, Some("2026-12-01T00:00:00Z")),
            playlist("fav", "Favorite Songs", true, Some("2026-08-01T00:00:00Z")),
            playlist("cat", "Catalog Mix", true, Some("2026-12-02T00:00:00Z")),
            playlist("pending-playlist-1", "Still Saving", true, None),
        ]);
        if let Load::Ready(list) = &mut lyra.lib_playlists {
            list[4].is_library = false;
        }
        lyra.toggle_playlist_pin("old");
        let got: Vec<_> = rows(&lyra)
            .into_iter()
            .map(|row| (row.title, row.enabled))
            .collect();
        assert_eq!(
            got,
            vec![
                ("Older".into(), true),
                ("Piano Chill".into(), false),
                ("Favorite Songs".into(), false),
                ("Mine".into(), true),
                ("Still Saving".into(), false),
            ]
        );
        assert!(got.iter().all(|(title, _)| title != "Catalog Mix"));
    }

    #[test]
    fn new_playlist_label_names_the_multi_song_action() {
        assert_eq!(new_playlist_label(0), "New Playlist…");
        assert_eq!(new_playlist_label(1), "New Playlist…");
        assert_eq!(new_playlist_label(2), "Add to New Playlist…");
        assert_eq!(new_playlist_label(12), "Add to New Playlist…");
    }
}
