//! The new-playlist sheet: a name, an optional description, and Create.
//! Description is sent only with the create call. Apple documents no later edit.

use lyra_core::Track;
use rune::{Color, El, Tx, col, el, row, text, text_input};

use crate::app::Lyra;
use crate::theme::{self, Theme};

use super::kit::{Tint, glass};

/// Fields for a playlist that does not exist yet. `tracks` are optional songs
/// to put on it (Add to New Playlist…).
#[derive(Clone, Debug)]
pub struct NewPlaylistEditor {
    pub name: rune::TextEdit,
    pub description: rune::TextEdit,
    pub tracks: Vec<Track>,
}

pub fn sheet(_s: &Lyra, editor: &NewPlaylistEditor, t: Theme) -> El {
    let blank = editor.name.text.trim().is_empty();
    let count = editor.tracks.len();
    let dim = Color::BLACK.alpha(if t.dark { 0.55 } else { 0.28 });
    el().key("new-playlist-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .child(
            el().key("new-playlist-dim")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(dim)
                .a11y_hidden()
                .on_press(|s: &mut Lyra| s.cancel_new_playlist()),
        )
        .child(
            el().key("new-playlist-align")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(card(editor, count, blank, t)),
        )
}

fn card(editor: &NewPlaylistEditor, count: usize, blank: bool, t: Theme) -> El {
    let mut body = col()
        .key("new-playlist-card")
        .w(400.0)
        .px(22.0)
        .py(20.0)
        .gap(14.0)
        .child(text("New Playlist").font(theme::H3).color(t.text));
    if count > 0 {
        let songs = if count == 1 { "song" } else { "songs" };
        body = body.child(
            text(format!("{count} {songs}"))
                .font(theme::SMALL)
                .color(t.text2),
        );
    }
    body = body
        .child(name_field(editor, t))
        .child(description_field(editor, t))
        .child(buttons(blank, t));
    glass(
        body.role("dialog").label("New Playlist"),
        16.0,
        Tint::Panel,
        t,
    )
    .modal(true, |s: &mut Lyra| s.cancel_new_playlist())
}

fn name_field(editor: &NewPlaylistEditor, t: Theme) -> El {
    field_box(
        "new-playlist-name",
        true,
        t,
        text_input(&editor.name, theme::BODY)
            .key("new-playlist-name")
            .label("Playlist Name")
            .w_full()
            .h(36.0)
            .single_line()
            .placeholder("Playlist Name", t.text3)
            .color(t.text)
            .on_edit(|s: &mut Lyra| &mut s.new_playlist.as_mut().expect("new playlist").name)
            .on_submit(|s: &mut Lyra, _: &mut Tx| s.submit_new_playlist()),
    )
}

fn description_field(editor: &NewPlaylistEditor, t: Theme) -> El {
    field_box(
        "new-playlist-description",
        false,
        t,
        text_input(&editor.description, theme::BODY)
            .key("new-playlist-description")
            .label("Description")
            .w_full()
            .h(72.0)
            .placeholder("Description", t.text3)
            .color(t.text)
            .on_edit(|s: &mut Lyra| &mut s.new_playlist.as_mut().expect("new playlist").description)
            .on_submit(|s: &mut Lyra, _: &mut Tx| s.submit_new_playlist()),
    )
}

fn field_box(key: &str, single: bool, t: Theme, input: El) -> El {
    el().key(format!("{key}-box"))
        .w_full()
        .px(12.0)
        .py(if single { 0.0 } else { 8.0 })
        .radius(10.0)
        .fill(if t.dark {
            Color::WHITE.alpha(0.06)
        } else {
            Color::BLACK.alpha(0.04)
        })
        .child(input)
}

fn buttons(blank: bool, t: Theme) -> El {
    row()
        .key("new-playlist-actions")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(plain_button(
            "new-playlist-cancel",
            "Cancel",
            false,
            false,
            t,
            |s| s.cancel_new_playlist(),
        ))
        .child(plain_button(
            "new-playlist-create",
            "Create",
            true,
            blank,
            t,
            |s| s.submit_new_playlist(),
        ))
}

fn plain_button(
    key: &'static str,
    label: &'static str,
    primary: bool,
    disabled: bool,
    t: Theme,
    on_press: impl Fn(&mut Lyra) + 'static,
) -> El {
    let mut button = row()
        .key(key)
        .h(32.0)
        .px(16.0)
        .radius(8.0)
        .center()
        .role("button")
        .label(label)
        .focusable(!disabled)
        .disabled(disabled)
        .fill(if primary && !disabled {
            t.accent
        } else {
            t.control
        })
        .child(text(label).font(theme::BODY_STRONG).color(if disabled {
            t.text3
        } else if primary {
            Color::WHITE
        } else {
            t.text
        }));
    if !disabled {
        button = button
            .hover(if primary { t.accent } else { t.hover })
            .press(if primary { t.accent } else { t.press })
            .on_press(on_press);
    }
    button
}
