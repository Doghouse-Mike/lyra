//! Audio output device picker (playbar popover + Settings), Settings → Playback card,
//! and the compact Tahoe-style 10-band Equalizer sheet.

use lyra_core::{AudioOutputDevice, EQ_BAND_LABELS, EqualizerPreset, OutputKind};
use rune::{Align, Color, Drag, El, Phase, Side, Tx, col, el, row, text};

use crate::app::{Load, Lyra};
use crate::icons;
use crate::theme::{self, Theme};
use crate::ui::kit::{self, Tint, glass, ic, icon_btn, secondary_btn, toggle_btn};
use crate::ui::settings::{card_head, switch};

/// Playbar button next to volume (Music's AirPlay / Audio Output equivalent).
pub fn output_button(s: &Lyra, t: Theme) -> El {
    toggle_btn(
        "output-toggle",
        &icons::AIRPLAY,
        15.5,
        s.output_picker_open,
        "Audio output",
        t,
    )
    .on_press(|s: &mut Lyra| s.toggle_output_picker())
}

/// Icon for an output device's kind.
fn kind_icon(kind: OutputKind) -> &'static rune::Icon {
    match kind {
        OutputKind::Speaker => &icons::SPEAKER,
        OutputKind::Headphones => &icons::HEADPHONES,
        OutputKind::Display => &icons::DISPLAY,
        OutputKind::Usb => &icons::DAC,
        OutputKind::Bluetooth => &icons::BLUETOOTH,
    }
}

/// One selectable output: a round kind icon (filled with the accent while audio goes there,
/// as in Control Center), the name, and "System default" under the system's own output.
/// Choosing that one follows the system default. `on_glass` picks the popover's fills.
fn device_row(key: String, dev: &AudioOutputDevice, on_glass: bool, t: Theme) -> El {
    let id = if dev.system_default {
        String::new()
    } else {
        dev.id.clone()
    };
    let active = dev.active;
    let subtitle = if dev.system_default {
        "System default"
    } else {
        ""
    };
    let (badge, glyph) = if active {
        (t.accent, Color::WHITE)
    } else {
        (t.control, t.text2)
    };
    let mut names = col().gap(1.0).grow(1.0).shrink().min_w(0.0).child(
        text(dev.name.as_str())
            .font(if active {
                theme::BODY_STRONG
            } else {
                theme::BODY
            })
            .color(t.text)
            .w_full()
            .truncate(),
    );
    if !subtitle.is_empty() {
        names = names.child(
            text(subtitle)
                .font(theme::SMALL)
                .color(t.text3)
                .w_full()
                .truncate(),
        );
    }
    let label = if subtitle.is_empty() {
        dev.name.clone()
    } else {
        format!("{}, {subtitle}", dev.name)
    };
    let mut item = row()
        .key(key)
        .w_full()
        .min_h(42.0)
        .px(8.0)
        .py(5.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .role(if on_glass { "menuitemradio" } else { "radio" })
        .label(label)
        .checked(active)
        .focusable(true)
        .hover(if on_glass { t.glass.hover } else { t.hover })
        .press(t.press)
        .on_press(move |s: &mut Lyra| s.select_output_device(id.clone()))
        .child(
            el().size(28.0, 28.0)
                .radius(14.0)
                .fill(badge)
                .center()
                .child(ic(kind_icon(dev.kind), 15.0, glyph)),
        )
        .child(names);
    if active {
        item = item.fill(if on_glass { t.glass.sel } else { t.hover });
    }
    item
}

/// A footer action in the popover: icon, label and a quiet value on the right.
fn popover_action(
    key: &str,
    icon: &'static rune::Icon,
    label: &str,
    (value, color): (&str, Color),
    t: Theme,
) -> El {
    row()
        .key(key)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .role("menuitem")
        .label(label.trim_end_matches('…'))
        .focusable(true)
        .hover(t.glass.hover)
        .press(t.press)
        .child(
            el().size(28.0, 16.0)
                .center()
                .child(ic(icon, 14.0, t.text2)),
        )
        .child(text(label).font(theme::BODY).color(t.text).grow(1.0))
        .child(text(value).font(theme::SMALL).color(color))
}

/// Liquid Glass popover anchored above the playbar's Audio Output button.
pub fn output_popover(s: &Lyra, t: Theme) -> El {
    let mut body = col()
        .key("output-popover-body")
        .w(300.0)
        .px(6.0)
        .py(8.0)
        .gap(2.0);

    body = body.child(
        el().w_full().px(10.0).pb(4.0).child(
            text("Audio Output")
                .font(theme::SMALL_STRONG)
                .color(t.text2),
        ),
    );

    match &s.output_devices {
        Load::Ready(devices) if !devices.is_empty() => {
            for (idx, dev) in devices.iter().enumerate() {
                body = body.child(device_row(format!("out-dev-{idx}"), dev, true, t));
            }
        }
        Load::Ready(_) => {
            body = body.child(
                el().px(10.0).py(10.0).child(
                    text("No audio outputs found.")
                        .font(theme::SMALL)
                        .color(t.text3),
                ),
            );
        }
        Load::Failed(msg) => {
            body = body.child(
                el().px(10.0).py(8.0).child(
                    text(msg.as_str())
                        .font(theme::SMALL)
                        .color(t.red)
                        .w_full()
                        .wrap(),
                ),
            );
        }
        Load::Idle | Load::Loading => {
            body = body.child(
                el().px(10.0).py(10.0).child(
                    text("Looking for audio outputs…")
                        .font(theme::SMALL)
                        .color(t.text3),
                ),
            );
        }
    }

    if let Some(err) = &s.output_error {
        body = body.child(
            el().px(10.0).pt(4.0).child(
                text(err.as_str())
                    .font(theme::SMALL)
                    .color(t.red)
                    .w_full()
                    .wrap(),
            ),
        );
    }

    let eq = if s.equalizer.enabled {
        (s.equalizer.preset.label(), t.accent_text)
    } else {
        ("Off", t.text3)
    };
    body = body.child(sep(t)).child(
        popover_action("out-open-eq", &icons::SLIDERS, "Equalizer…", eq, t)
            .on_press(|s: &mut Lyra| s.open_equalizer()),
    );

    let panel = glass(
        body.key("output-popover").role("menu"),
        14.0,
        Tint::Panel,
        t,
    );
    let panel = if t.glass.solid {
        panel
    } else {
        panel.fill(t.glass.bar.alpha((t.glass.bar.a + 0.06).min(0.95)))
    };
    panel
        .anchored("output-toggle".to_string(), Side::Top, Align::End, 10.0)
        .modal(true, |s: &mut Lyra| s.close_output_picker())
        .on_escape(|s: &mut Lyra, _| s.close_output_picker())
}

/// Settings → Playback card: live Audio Output selector + Equalizer controls.
pub fn playback_card(s: &Lyra, t: Theme) -> El {
    let mut c = kit::surface_card("playback", t).child(card_head(
        "Playback",
        "Choose where Lyra plays, and shape the sound with the equalizer.",
        t,
    ));

    // Audio Output section
    let mut out_col = col()
        .w_full()
        .gap(6.0)
        .child(text("Audio output").font(theme::BODY).color(t.text));
    if let Load::Failed(msg) = &s.output_devices {
        out_col = out_col.child(
            text(msg.as_str())
                .font(theme::SMALL)
                .color(t.red)
                .w_full()
                .wrap(),
        );
    }

    if let Some(devices) = s.output_devices.ready()
        && !devices.is_empty()
    {
        let mut list = col()
            .key("settings-output-list")
            .w_full()
            .padding(4.0)
            .radius(8.0)
            .fill(t.surface_alt)
            .border(t.hair, t.sep_subtle)
            .role("radiogroup")
            .label("Audio output device");
        for (i, dev) in devices.iter().enumerate() {
            list = list.child(device_row(format!("settings-out-{i}"), dev, false, t));
        }
        out_col = out_col.child(list);
    }

    c = c
        .child(out_col)
        .child(el().w_full().h(t.hair).fill(t.sep_subtle));

    // Equalizer row
    let eq_sub = if s.equalizer.enabled {
        format!("On · {}", s.equalizer.preset.label())
    } else {
        "Off · 10-band graphic equalizer".into()
    };
    let card = c.child(
        row()
            .w_full()
            .center_y()
            .gap(12.0)
            .child(
                col()
                    .gap(2.0)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(text("Equalizer").font(theme::BODY).color(t.text))
                    .child(
                        text(eq_sub)
                            .font(theme::SMALL)
                            .color(if s.equalizer.enabled {
                                t.accent_text
                            } else {
                                t.text3
                            }),
                    ),
            )
            .child(
                secondary_btn("settings-eq-open", Some(&icons::SLIDERS), "Equalizer…", t)
                    .h(30.0)
                    .px(12.0)
                    .on_press(|s: &mut Lyra| s.open_equalizer()),
            )
            .child(
                switch("settings-eq-switch", "Equalizer", s.equalizer.enabled, t).on_press(
                    |s: &mut Lyra| {
                        let next = !s.equalizer.enabled;
                        s.set_equalizer_enabled(next);
                    },
                ),
            ),
    );
    if s.be.mock {
        card
    } else {
        card.child(el().w_full().h(t.hair).fill(t.sep_subtle))
            .child(super::downloads::cache_settings(s, t))
    }
}

/// Compact macOS 26 Tahoe Equalizer sheet: preset picker + Preamp + 10 vertical band sliders.
pub fn equalizer_sheet(s: &Lyra, win_w: f32, t: Theme) -> El {
    let sheet_w = (win_w - 48.0).clamp(440.0, 620.0);
    let eq = &s.equalizer;

    let header = row()
        .key("eq-header")
        .w_full()
        .center_y()
        .gap(10.0)
        .child(ic(&icons::SLIDERS, 16.0, t.accent_text))
        .child(text("Equalizer").font(theme::H3).color(t.text).grow(1.0))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text(if eq.enabled { "On" } else { "Off" })
                        .font(theme::SMALL_STRONG)
                        .color(if eq.enabled { t.text } else { t.text3 }),
                )
                .child(
                    switch("eq-switch", "Enable Equalizer", eq.enabled, t).on_press(
                        |s: &mut Lyra| {
                            let next = !s.equalizer.enabled;
                            s.set_equalizer_enabled(next);
                        },
                    ),
                ),
        )
        .child(
            icon_btn("eq-close", &icons::CLOSE, 13.5, t.text2, "Close", t)
                .on_press(|s: &mut Lyra| s.close_equalizer()),
        );

    let preset_btn = row()
        .key("eq-preset-btn")
        .h(30.0)
        .w(188.0)
        .px(11.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .fill(t.surface_alt)
        .border(t.hair, t.sep)
        .role("button")
        .label("Equalizer preset")
        .focusable(true)
        .hover(t.hover)
        .press(t.press)
        .on_press(|s: &mut Lyra| {
            s.eq_preset_menu_open = !s.eq_preset_menu_open;
        })
        .child(
            text(eq.preset.label())
                .font(theme::BODY_STRONG)
                .color(t.text)
                .grow(1.0)
                .truncate(),
        )
        .child(ic(&icons::CHEVRON_DOWN, 12.0, t.text2));

    let preset_row = row()
        .key("eq-preset-row")
        .w_full()
        .center_y()
        .gap(10.0)
        .child(text("Preset").font(theme::SMALL_STRONG).color(t.text2))
        .child(preset_btn)
        .child(el().grow(1.0))
        .child(
            secondary_btn("eq-reset", None, "Reset", t)
                .h(30.0)
                .px(12.0)
                .on_press(|s: &mut Lyra| s.reset_equalizer()),
        );

    // 10-band + Preamp vertical slider deck
    let track_h = 152.0;
    let scale_col = col()
        .key("eq-scale")
        .w(40.0)
        .h(track_h)
        .items_end()
        .child(text("+12 dB").font(theme::NUM_TINY).color(t.text3))
        .child(el().grow(1.0))
        .child(text("0 dB").font(theme::NUM_TINY).color(t.text2))
        .child(el().grow(1.0))
        .child(text("-12 dB").font(theme::NUM_TINY).color(t.text3));

    let mut sliders = row()
        .key("eq-sliders")
        .w_full()
        .gap(2.0)
        .items_start()
        .child(col().w(40.0).gap(6.0).child(scale_col).child(el().h(26.0)))
        .child(eq_fader(
            "eq-preamp",
            "Pre",
            eq.preamp,
            eq.enabled,
            track_h,
            t,
            |s, db, commit| {
                s.set_equalizer_preamp_preview(db);
                if commit {
                    s.equalizer.enabled = true;
                    s.commit_equalizer();
                }
            },
        ))
        .child(
            el().w(10.0)
                .h(track_h)
                .center()
                .child(el().w(t.hair).h(track_h - 12.0).fill(t.sep)),
        );

    for (i, label) in EQ_BAND_LABELS.iter().enumerate() {
        sliders = sliders.child(eq_fader(
            &format!("eq-band-{i}"),
            label,
            eq.bands[i],
            eq.enabled,
            track_h,
            t,
            move |s, db, commit| {
                s.set_equalizer_band_preview(i, db);
                if commit {
                    s.equalizer.enabled = true;
                    s.commit_equalizer();
                }
            },
        ));
    }

    let deck = el()
        .key("eq-deck")
        .w_full()
        .px(12.0)
        .py(14.0)
        .radius(10.0)
        .fill(t.surface_alt)
        .border(t.hair, t.sep_subtle)
        .opacity(if eq.enabled { 1.0 } else { 0.62 })
        .child(sliders);

    // Quick preset strip (compact Tahoe pills for the most used presets, full list in dropdown)
    let inner = col()
        .key("eq-sheet-inner")
        .w(sheet_w)
        .padding(20.0)
        .gap(14.0)
        .child(header)
        .child(el().w_full().h(t.hair).fill(t.sep_subtle))
        .child(preset_row)
        .child(deck);

    let mut overlay = kit::modal_sheet(
        inner,
        "eq-overlay",
        "eq-scrim",
        "eq-sheet",
        "Equalizer",
        t,
        |s| {
            if s.eq_preset_menu_open {
                s.eq_preset_menu_open = false;
            } else {
                s.close_equalizer();
            }
        },
    );

    if s.eq_preset_menu_open {
        overlay = overlay.child(eq_preset_popover(s, t));
    }

    overlay
}

fn eq_preset_popover(s: &Lyra, t: Theme) -> El {
    let mut list = col()
        .key("eq-preset-list")
        .w(204.0)
        .px(5.0)
        .py(5.0)
        .gap(1.0);
    for preset in EqualizerPreset::ALL {
        let active = s.equalizer.preset == preset;
        let mut r = row()
            .key(format!("eq-p-{preset:?}"))
            .w_full()
            .h(26.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(6.0)
            .role("menuitemradio")
            .label(preset.label())
            .checked(active)
            .focusable(true)
            .hover(t.glass.hover)
            .press(t.press)
            .on_press(move |s: &mut Lyra| s.select_equalizer_preset(preset));
        if active {
            r = r.fill(t.glass.sel);
        }
        r = r
            .child(el().size(13.0, 13.0).center().child(if active {
                ic(&icons::CHECK, 12.0, t.accent_text)
            } else {
                el().size(12.0, 12.0)
            }))
            .child(
                text(preset.label())
                    .font(if active {
                        theme::SMALL_STRONG
                    } else {
                        theme::SMALL
                    })
                    .color(if active { t.text } else { t.text2 }),
            );
        list = list.child(r);
    }
    let pop = glass(
        list.key("eq-preset-menu").role("menu"),
        10.0,
        Tint::Panel,
        t,
    );
    let pop = if t.glass.solid {
        pop
    } else {
        pop.fill(t.glass.bar.alpha((t.glass.bar.a + 0.08).min(0.97)))
    };
    pop.anchored("eq-preset-btn".to_string(), Side::Bottom, Align::Start, 4.0)
        .modal(true, |s: &mut Lyra| s.eq_preset_menu_open = false)
        .on_escape(|s: &mut Lyra, _| s.eq_preset_menu_open = false)
}

fn eq_fader(
    key: &str,
    label: &str,
    db: f32,
    enabled: bool,
    track_h: f32,
    t: Theme,
    on_change: impl Fn(&mut Lyra, f32, bool) + 'static,
) -> El {
    let clamped = db.clamp(-12.0, 12.0);
    // 0.0 at top (+12 dB), 1.0 at bottom (-12 dB)
    let frac = (12.0 - clamped) / 24.0;
    let thumb = 13.0;
    let travel = track_h - thumb;
    let thumb_y = (frac * travel).clamp(0.0, travel);
    let mid_y = track_h / 2.0;
    let knob_center = thumb_y + thumb / 2.0;
    let fill_top = knob_center.min(mid_y);
    let fill_h = (knob_center - mid_y).abs();
    let col_w = 40.0;
    let track_x = (col_w - 4.0) / 2.0;
    let fill_color = if enabled { t.accent } else { t.text3 };

    let slider = el()
        .key(key)
        .size(col_w, track_h)
        .role("slider")
        .label(format!("{label} Hz"))
        .range_value(f64::from(clamped), -12.0, 12.0)
        .focusable(true)
        .on_drag(move |s: &mut Lyra, d: &mut Drag, _tx: &mut Tx| {
            let f = (d.y / d.h.max(1.0)).clamp(0.0, 1.0);
            let next_db = 12.0 - f * 24.0;
            on_change(s, next_db, d.phase == Phase::Up);
        })
        // Zero-line center tick
        .child(
            el().absolute((col_w - 12.0) / 2.0, mid_y - 0.5)
                .size(12.0, 1.0)
                .fill(t.sep)
                .a11y_hidden(),
        )
        // Track rail
        .child(
            el().absolute(track_x, 0.0)
                .size(4.0, track_h)
                .radius(2.0)
                .fill(t.track)
                .a11y_hidden(),
        )
        // Active fill from 0 dB center to knob
        .child(
            el().absolute(track_x, fill_top)
                .size(4.0, fill_h)
                .radius(2.0)
                .fill(fill_color)
                .a11y_hidden(),
        )
        // Knob
        .child(
            el().absolute((col_w - thumb) / 2.0, thumb_y)
                .size(thumb, thumb)
                .radius(thumb / 2.0)
                .fill(if t.dark {
                    Color::srgb(0xE5E5EA)
                } else {
                    Color::WHITE
                })
                .border(0.75, Color::BLACK.alpha(if t.dark { 0.25 } else { 0.20 }))
                .shadow(1.0, 2.5, Color::BLACK.alpha(0.24))
                .a11y_hidden(),
        );

    let db_str = if clamped.abs() < 0.05 {
        "0".into()
    } else if clamped > 0.0 {
        format!("+{clamped:.1}")
    } else {
        format!("{clamped:.1}")
    };

    col()
        .grow(1.0)
        .items_center()
        .gap(4.0)
        .child(slider)
        .child(text(label).font(theme::NUM_TINY).color(t.text2))
        .child(text(db_str).font(theme::NUM_TINY).color(t.text3))
}

fn sep(t: Theme) -> El {
    el().w_full()
        .py(4.0)
        .px(8.0)
        .child(el().w_full().h(t.hair).fill(t.sep_subtle))
}
