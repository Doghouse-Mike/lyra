//! Settings page: appearance, desktop integration, audio quality, account, and lossless.

use lyra_core::QualityPref;
use rune::{Color, El, col, el, row, secret_input, text, text_input};

use super::pages::page_header;
use crate::app::{AccountUi, Appearance, DrmUi, Load, Lyra};
use crate::icons;
use crate::theme::{self, Theme};
use crate::ui::kit::{self, accent_btn, ic, rise, secondary_btn};

// ── Settings ─────────────────────────────────────────────────────────────────

pub(super) fn page(s: &Lyra, w: f32, t: Theme) -> El {
    col()
        .key("settings")
        .w_full()
        .max_w(740.0)
        .gap(16.0)
        .child(page_header("Settings", None, t))
        .child(rise(appearance_card(s, t), 0))
        .child(rise(desktop_card(s, t), 1))
        .child(rise(account_card(s, w, t), 2))
        .child(rise(super::sound::playback_card(s, t), 3))
        .child(rise(quality_card(s, t), 4))
        .child(rise(lossless_card(s, w, t), 5))
}

pub(super) fn card_head(title: &str, body: &str, t: Theme) -> El {
    col()
        .gap(3.0)
        .w_full()
        .child(text(title).font(theme::H3).color(t.text))
        .child(text(body).font(theme::SMALL).color(t.text2).w_full().wrap())
}

fn appearance_card(s: &Lyra, t: Theme) -> El {
    let options = [
        (Appearance::System, "System"),
        (Appearance::Light, "Light"),
        (Appearance::Dark, "Dark"),
    ];
    let (seg_w, seg_h, pad) = (210.0, 28.0, 2.0);
    let each = (seg_w - pad * 2.0) / 3.0;
    let idx = options
        .iter()
        .position(|(a, _)| *a == s.appearance)
        .unwrap_or(2);
    let mut segs = row().key("appearance-segs");
    for (i, (a, label)) in options.into_iter().enumerate() {
        let on = i == idx;
        segs = segs.child(
            el().key(format!("theme-{label}"))
                .size(each, seg_h - pad * 2.0)
                .center()
                .radius(5.0)
                .hover(if on { Color::TRANSPARENT } else { t.hover })
                .role("segment")
                .label(label)
                .checked(on)
                .focusable(true)
                .on_press(move |s: &mut Lyra, tx: &mut rune::Tx| {
                    s.appearance = a;
                    tx.set_color_scheme(a.to_color_scheme());
                    tx.color_motion(theme::SNAP);
                    s.save_soon();
                })
                .child(
                    text(label)
                        .font(if on {
                            theme::SMALL_STRONG
                        } else {
                            theme::SMALL
                        })
                        .color(if on { t.text } else { t.text2 }),
                ),
        );
    }
    let segmented = el()
        .key("appearance-segmented")
        .role("segmented")
        .size(seg_w, seg_h)
        .padding(pad)
        .radius(7.0)
        .fill(t.surface_alt)
        .border(t.hair, t.sep)
        .motion(theme::SNAP)
        .child(
            el().key("seg-indicator")
                .size(each, seg_h - pad * 2.0)
                .absolute(pad + idx as f32 * each, pad)
                .radius(5.0)
                .fill(if t.dark {
                    Color::srgb(0x3A3A3D)
                } else {
                    Color::WHITE
                })
                .shadow(0.5, 2.0, t.shadow_soft)
                .motion(theme::SNAP)
                .a11y_hidden(),
        )
        .child(segs);

    kit::surface_card("appearance", t)
        .child(card_head(
            "Appearance",
            "Choose light, dark, or match the system appearance.",
            t,
        ))
        .child(
            row()
                .w_full()
                .min_h(36.0)
                .flex_wrap()
                .gap(10.0)
                .center_y()
                .child(text("Theme").font(theme::BODY).color(t.text).grow(1.0))
                .child(segmented),
        )
        .child(el().w_full().h(t.hair).fill(t.sep_subtle))
        .child(toggle_row(
            "rm-switch",
            "Reduce motion",
            "Use simple crossfades and hold background motion in Now Playing.",
            s.reduce_motion,
            t,
            |s| {
                s.reduce_motion = !s.reduce_motion;
                s.save_soon();
            },
        ))
        .child(el().w_full().h(t.hair).fill(t.sep_subtle))
        .child(toggle_row(
            "rt-switch",
            "Reduce transparency",
            "Draw the sidebar and player as solid panels instead of glass.",
            s.reduce_transparency,
            t,
            |s| {
                s.reduce_transparency = !s.reduce_transparency;
                s.save_soon();
            },
        ))
}

fn desktop_card(s: &Lyra, t: Theme) -> El {
    kit::surface_card("desktop", t)
        .child(card_head(
            "Desktop & MiniPlayer",
            "Track notifications and compact floating playback.",
            t,
        ))
        .child(toggle_row(
            "notify-switch",
            "Track change notifications",
            "Show a desktop notification with artwork when a new song starts while Lyra is in the background.",
            s.notifications,
            t,
            |s| {
                s.notifications = !s.notifications;
                s.save_soon();
            },
        ))
        .child(el().w_full().h(t.hair).fill(t.sep_subtle))
        .child(toggle_row(
            "mini-ontop-switch",
            "Keep MiniPlayer on top",
            "Float the MiniPlayer above other windows where supported.",
            s.mini.on_top,
            t,
            |s| s.toggle_mini_on_top(),
        ))
}

fn toggle_row(
    key: &str,
    title: &str,
    subtitle: &str,
    on: bool,
    t: Theme,
    on_press: impl Fn(&mut Lyra) + Send + Sync + 'static,
) -> El {
    row()
        .w_full()
        .center_y()
        .gap(14.0)
        .child(
            col()
                .gap(2.0)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(title).font(theme::BODY).color(t.text))
                .child(
                    text(subtitle)
                        .font(theme::SMALL)
                        .color(t.text3)
                        .w_full()
                        .wrap(),
                ),
        )
        .child(switch(key, title, on, t).on_press(on_press))
}

fn quality_card(s: &Lyra, t: Theme) -> El {
    let opts = [
        (
            QualityPref::High,
            "High quality",
            "AAC 256 kbps",
            "Uses less bandwidth",
        ),
        (
            QualityPref::Lossless,
            "Lossless",
            "ALAC 24-bit/48 kHz",
            "CD quality and above",
        ),
        (
            QualityPref::HiResLossless,
            "Hi-Res Lossless",
            "ALAC 24-bit/192 kHz",
            "External DAC recommended for full rate",
        ),
    ];
    let mut c = kit::surface_card("quality", t).child(card_head(
        "Audio quality",
        "Streaming format for playback. Changing this restarts the current track at the same position.",
        t,
    ));
    let mut list = col()
        .gap(0.0)
        .w_full()
        .role("radiogroup")
        .label("Audio quality");
    for (idx, (q, title, spec, desc)) in opts.into_iter().enumerate() {
        let on = s.pref == q;
        let r = row()
            .key(format!("q-{q:?}"))
            .w_full()
            .min_h(46.0)
            .px(10.0)
            .py(8.0)
            .gap(12.0)
            .center_y()
            .radius(6.0)
            .hover(t.hover)
            .motion(theme::SNAP)
            .role("radio")
            .label(title)
            .checked(on)
            .focusable(true)
            .on_press(move |s: &mut Lyra| s.set_quality(q))
            .child(radio(on, t))
            .child(
                col()
                    .gap(1.0)
                    .grow(1.0)
                    .shrink()
                    .min_w(0.0)
                    .child(
                        text(title)
                            .font(theme::BODY_STRONG)
                            .color(t.text)
                            .w_full()
                            .wrap(),
                    )
                    .child(text(desc).font(theme::SMALL).color(t.text3).w_full().wrap()),
            )
            .child(text(spec).font(theme::NUM).color(t.text2));
        list = list.child(r);
        if idx < 2 {
            list = list.child(
                el().w_full()
                    .px(10.0)
                    .child(el().w_full().h(t.hair).fill(t.sep_subtle)),
            );
        }
    }
    c = c.child(list);
    if let Some(q) = &s.quality {
        c = c.child(
            row()
                .gap(8.0)
                .center_y()
                .pt(2.0)
                .child(text("Now streaming:").font(theme::SMALL).color(t.text3))
                .child(kit::stream_readout("q-now", q, t.text2)),
        );
    }
    c
}

fn radio(on: bool, t: Theme) -> El {
    el().size(17.0, 17.0)
        .radius(8.5)
        .center()
        .border(
            if on { 5.0 } else { 1.5 },
            if on { t.accent } else { t.text3 },
        )
        .motion(theme::SNAP)
}

fn status_dot(c: Color) -> El {
    el().size(8.0, 8.0).radius(4.0).fill(c)
}

fn account_card(s: &Lyra, w: f32, t: Theme) -> El {
    let native = s.native_sign_in_available();
    let mut c = kit::surface_card("account", t).child(card_head(
        "Apple Music account",
        if s.be.mock {
            "Offline demo. Open Lyra without --mock to use your Apple Music account."
        } else if native {
            "Sign in once with your Apple ID for your library, recommendations and lossless audio. Your password goes only to Apple and is never saved."
        } else {
            "Sign in through Apple's web player to access your library and the full catalog."
        },
        t,
    ));
    let status = |dot: Color, msg: String, action: Option<El>| {
        let mut r = row()
            .w_full()
            .flex_wrap()
            .gap(12.0)
            .center_y()
            .role("status")
            .child(status_dot(dot))
            .child(
                text(msg)
                    .font(theme::BODY)
                    .color(t.text2)
                    .grow(1.0)
                    .shrink()
                    .wrap(),
            );
        if let Some(a) = action {
            r = r.child(a);
        }
        r
    };
    let web_btn = |key: &str, label: &str, primary: bool| {
        let b = if primary {
            accent_btn(key, Some(&icons::LOCK), label, t)
        } else {
            secondary_btn(key, None, label, t)
        };
        b.on_press(|s: &mut Lyra| s.sign_in_web())
    };
    match &s.settings.account {
        AccountUi::SignedIn { storefront } => {
            let msg = if s.be.mock {
                "Demo session active".to_string()
            } else if s.lossless_active() {
                format!(
                    "Signed in · storefront {} · lossless on",
                    storefront.to_uppercase()
                )
            } else if s.drm_restoring() {
                format!(
                    "Signed in · storefront {} · starting lossless…",
                    storefront.to_uppercase()
                )
            } else if s.native_sign_in_available() {
                format!(
                    "Signed in · storefront {} · Apple ID sign-in needed below to play",
                    storefront.to_uppercase()
                )
            } else {
                format!("Signed in · storefront {}", storefront.to_uppercase())
            };
            let out = secondary_btn("acct-out", None, "Sign out", t)
                .on_press(|s: &mut Lyra| s.sign_out());
            c.child(status(t.green, msg, Some(out)))
        }
        AccountUi::SigningIn => c.child(status(
            t.amber,
            "Waiting for the Apple Music web sign-in window…".into(),
            None,
        )),
        AccountUi::Linking => c.child(status(
            t.amber,
            "Signed in. Loading your library…".into(),
            None,
        )),
        _ if s.on_code_step() => c.child(sign_in_form(s, "Sign in", None, w, t)),
        // Stored credentials or a saved Apple ID session are still being read. Not
        // signed out yet, so no sign-in form.
        AccountUi::SignedOut if !s.be.mock && (!s.settings.restored || s.drm_restoring()) => c
            .child(status(
                t.amber,
                "Restoring your Apple Music account…".into(),
                None,
            )),
        AccountUi::LinkFailed { message, rejected } => {
            let mut actions = row().gap(10.0).w_full().child(el().grow(1.0));
            if !rejected {
                actions = actions.child(
                    secondary_btn("acct-retry", None, "Try again", t)
                        .on_press(|s: &mut Lyra| s.link_drm_account()),
                );
            }
            c.child(status(t.amber, message.clone(), None))
                .child(actions.child(web_btn(
                    "acct-web",
                    "Sign in with Apple Music on the web",
                    *rejected,
                )))
        }
        other => {
            if let Some(notice) = &s.settings.session_notice {
                c = c.child(status(t.amber, notice.clone(), None));
            }
            if let AccountUi::Failed(e) = other {
                c = c.child(status(t.red, e.clone(), None));
            }
            if native {
                let web = link_btn("acct-web", "Sign in with Apple Music on the web instead", t)
                    .on_press(|s: &mut Lyra| s.sign_in_web());
                return c.child(sign_in_form(s, "Sign in", Some(web), w, t));
            }
            let note = if s.settings.runtime_missing {
                "Lossless needs the FairPlay libraries first (see Lossless audio below). Until then, sign in on the web for your library."
            } else {
                match &s.settings.lossless {
                    Load::Idle | Load::Loading => "Checking lossless support…",
                    _ => {
                        "Lossless isn't available with this engine, so Apple ID sign-in isn't either. Sign in on the web for your library."
                    }
                }
            };
            c.child(status(t.text3, note.into(), None)).child(
                row().w_full().child(el().grow(1.0)).child(web_btn(
                    "acct-in",
                    "Sign in to Apple Music",
                    true,
                )),
            )
        }
    }
}

fn error_line(msg: &str, t: Theme) -> El {
    text(msg).font(theme::SMALL).color(t.red).w_full().wrap()
}

/// A quiet text-only button for an alternative path.
fn link_btn(key: &str, label: &str, t: Theme) -> El {
    row()
        .key(key)
        .h(28.0)
        .px(6.0)
        .center_y()
        .radius(6.0)
        .role("button")
        .label(label)
        .focusable(true)
        .hover(t.hover)
        .press(t.press)
        .motion(theme::SNAP)
        .child(text(label).font(theme::SMALL_STRONG).color(t.accent))
}

/// The verification-code step. Errors stay here; Cancel and "Send a new code" are the ways out.
/// "Text me instead" is not offered: the player can only submit the six digits Apple already sent.
fn sign_in_code(s: &Lyra, w: f32, t: Theme) -> El {
    let busy = s.settings.drm == DrmUi::Busy;
    let sending = busy && s.settings.code_resend;
    let verify = accent_btn(
        "drm-verify",
        Some(&icons::CHECK),
        if busy && !sending {
            "Verifying…"
        } else {
            "Verify"
        },
        t,
    );
    let resend = secondary_btn(
        "drm-resend",
        None,
        if sending {
            "Sending…"
        } else {
            "Send a new code"
        },
        t,
    );
    let cancel = secondary_btn("drm-cancel", None, "Cancel", t);
    let mut form = col()
        .key("signin-code")
        .gap(12.0)
        .w_full()
        .child(
            text("Enter the 6-digit verification code sent to your trusted devices.")
                .font(theme::BODY)
                .color(t.text2)
                .w_full()
                .wrap(),
        )
        .child(
            // Narrow windows stack the field above the button.
            if w < 420.0 { col() } else { row() }
                .gap(10.0)
                .items_end()
                .w_full()
                .child(field(
                    "f-code",
                    "Verification code",
                    text_input(
                        &s.settings.code,
                        theme::H3.tracking(5.0).features("'tnum' 1"),
                    )
                    .key("code-input")
                    .single_line()
                    .placeholder("000000", t.text3)
                    .color(t.text)
                    .on_edit(|s: &mut Lyra| &mut s.settings.code)
                    .on_input_change(|s: &mut Lyra, _| s.on_code_edited())
                    .on_submit(|s: &mut Lyra, _tx: &mut rune::Tx| s.drm_submit_code()),
                    t,
                ))
                .child(if busy {
                    verify.opacity(0.6)
                } else {
                    verify.on_press(|s: &mut Lyra| s.drm_submit_code())
                }),
        )
        .child(
            text("The code goes to your trusted devices. If you don't have one nearby, Apple can text it to your trusted phone number.")
                .font(theme::SMALL)
                .color(t.text3)
                .w_full()
                .wrap(),
        );
    if let Some(err) = &s.settings.code_error {
        form = form.child(error_line(err, t));
    }
    form.child(
        row()
            .gap(10.0)
            .center_y()
            .w_full()
            .child(cancel.on_press(|s: &mut Lyra| s.drm_cancel_code()))
            .child(el().grow(1.0))
            .child(if busy {
                resend.opacity(0.6)
            } else {
                resend.on_press(|s: &mut Lyra| s.drm_resend_code())
            }),
    )
}

/// The native Apple ID sign-in: Apple ID + password, then the 2FA code when Apple asks.
/// `alt` (an alternative sign-in) sits beside the button.
fn sign_in_form(s: &Lyra, cta: &str, alt: Option<El>, w: f32, t: Theme) -> El {
    // Narrow windows stack the fields instead of crushing them side by side.
    let pair = |narrow: bool| if narrow { col() } else { row() };
    let state = &s.settings.drm;
    if s.on_code_step() {
        return sign_in_code(s, w, t);
    }
    let busy = *state == DrmUi::Busy;
    let mut form = col().key("signin-form").gap(12.0).w_full().child(
        pair(w < 500.0)
            .gap(12.0)
            .w_full()
            .child(field(
                "f-id",
                "Apple ID",
                text_input(&s.settings.apple_id, theme::BODY)
                    .key("appleid-input")
                    .single_line()
                    .placeholder("name@example.com", t.text3)
                    .color(t.text)
                    .on_edit(|s: &mut Lyra| &mut s.settings.apple_id),
                t,
            ))
            .child(field(
                "f-pw",
                "Password",
                secret_input(&s.settings.password, theme::BODY)
                    .key("password-input")
                    .placeholder("Password", t.text3)
                    .color(t.text)
                    .on_secret_edit(|s: &mut Lyra| &mut s.settings.password)
                    .on_submit(|s: &mut Lyra, _tx: &mut rune::Tx| s.sign_in()),
                t,
            )),
    );
    let mut foot = row().gap(12.0).center_y().w_full();
    foot = match state {
        DrmUi::Failed(e) => foot.child(error_line(e, t).grow(1.0).shrink()),
        _ => foot.child(el().grow(1.0)),
    };
    if let Some(alt) = alt {
        foot = foot.child(alt);
    }
    let btn = accent_btn(
        "drm-in",
        Some(&icons::LOCK),
        if busy { "Signing in…" } else { cta },
        t,
    );
    form = form.child(foot.child(if busy {
        btn.opacity(0.6)
    } else {
        btn.on_press(|s: &mut Lyra| s.sign_in())
    }));
    form
}

fn field(key: &str, label: &str, input: El, t: Theme) -> El {
    col()
        .key(key)
        .gap(5.0)
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .w_full()
        .child(text(label).font(theme::SMALL_STRONG).color(t.text2))
        .child(
            row()
                .h(36.0)
                .px(10.0)
                .center_y()
                .radius(7.0)
                .w_full()
                .min_w(0.0)
                .fill(t.surface_alt)
                .border(t.hair, t.sep)
                .child(input.label(label).grow(1.0).shrink()),
        )
}

fn lossless_card(s: &Lyra, w: f32, t: Theme) -> El {
    if s.be.mock {
        return kit::surface_card("lossless", t).child(card_head(
            "Lossless audio",
            "Demo playback simulates audio quality. Open Lyra without --mock to set up lossless playback.",
            t,
        ));
    }
    if s.settings.runtime_missing {
        let mut card = kit::surface_card("lossless", t).child(card_head(
            "Set up lossless audio",
            "Lyra is using AAC. Download and verify the optional FairPlay libraries (about 65 MB) before signing in for lossless playback.",
            t,
        ));
        if let DrmUi::Failed(msg) = &s.settings.drm {
            card = card.child(
                text(msg.as_str())
                    .font(theme::SMALL)
                    .color(t.red)
                    .w_full()
                    .wrap(),
            );
        }
        return card.child(if s.settings.installing {
            let percent = s
                .settings
                .install
                .as_deref()
                .and_then(|p| p.fraction())
                .map_or(0.0, |f| f * 100.0);
            text(format!("Downloading and verifying… {percent:.0}%"))
                .font(theme::BODY)
                .color(t.text2)
        } else {
            accent_btn("runtime-install", None, "Download libraries", t)
                .on_press(|s: &mut Lyra| s.install_runtime())
        });
    }
    let mut c = kit::surface_card("lossless", t).child(card_head(
        "Lossless audio",
        "Lossless playback requires a FairPlay key session with your Apple ID. Credentials are sent only to Apple.",
        t,
    ));
    let (dot, msg) = match &s.settings.lossless {
        Load::Ready(l) if l.active => (t.green, format!("Active · {}", l.detail)),
        Load::Ready(_) if s.drm_restoring() => {
            (t.amber, "Restoring your Apple ID session…".to_string())
        }
        Load::Ready(l) if l.available => (
            t.amber,
            "Sign in to enable playback and lossless audio".to_string(),
        ),
        Load::Ready(l) => (t.text3, format!("Unavailable · {}", l.detail)),
        Load::Failed(e) => (t.red, e.clone()),
        _ => (t.text3, "Checking lossless status…".to_string()),
    };
    c = c.child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .px(12.0)
            .h(36.0)
            .radius(7.0)
            .fill(t.surface_alt)
            .border(t.hair, t.sep)
            .role("status")
            .child(status_dot(dot))
            .child(
                text(msg)
                    .font(theme::SMALL)
                    .color(t.text2)
                    .grow(1.0)
                    .shrink()
                    .truncate(),
            ),
    );
    if !s.be.mock && !s.lossless_available() {
        return c;
    }
    if s.drm_restoring() {
        return c;
    }
    if s.lossless_active() || s.settings.drm == DrmUi::Done {
        return c.child(
            row()
                .gap(10.0)
                .center_y()
                .child(ic(&icons::CHECK, 16.0, t.green))
                .child(
                    text("Lossless enabled · sign out from your Apple Music account above")
                        .font(theme::BODY_STRONG)
                        .color(t.text)
                        .grow(1.0)
                        .shrink()
                        .wrap(),
                ),
        );
    }
    if matches!(s.settings.account, AccountUi::SignedIn { .. }) {
        // Library signed in on the web: the Apple ID sign-in still turns on lossless.
        return c.child(sign_in_form(s, "Turn on playback & lossless", None, w, t));
    }
    if let DrmUi::Failed(e) = &s.settings.drm
        && matches!(s.settings.account, AccountUi::SignedOut)
        && !s.native_sign_in_available()
    {
        c = c.child(error_line(e, t));
    }
    c.child(
        text("Signing in to your Apple Music account above also turns on lossless.")
            .font(theme::SMALL)
            .color(t.text3)
            .w_full()
            .wrap(),
    )
}

pub fn switch(key: &str, label: &str, on: bool, t: Theme) -> El {
    let (w, h, k) = (38.0, 22.0, 18.0);
    let inset = (h - k) / 2.0;
    el().key(key)
        .size(w, h)
        .radius(h / 2.0)
        .fill(if on { t.accent } else { t.control })
        .motion(theme::SNAP)
        .role("switch")
        .label(label)
        .checked(on)
        .focusable(true)
        .child(
            el().key("knob")
                .absolute(if on { w - k - inset } else { inset }, inset)
                .size(k, k)
                .radius(k / 2.0)
                .fill(Color::WHITE)
                .shadow(1.0, 3.0, Color::BLACK.alpha(0.28))
                .motion(theme::SNAP),
        )
}
