//! Lyra's icon set: 24-unit SVG bodies drawn in the element's colour.

use rune::Icon;

macro_rules! stroke {
    ($name:ident, $id:literal, $d:literal) => {
        pub static $name: Icon = Icon {
            name: $id,
            view: 24.0,
            body: concat!(
                r#"<path d=""#, $d,
                r#"" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#
            ),
        };
    };
}

macro_rules! fill {
    ($name:ident, $id:literal, $d:literal) => {
        pub static $name: Icon = Icon {
            name: $id,
            view: 24.0,
            body: concat!(r#"<path d=""#, $d, r#"" fill="currentColor"/>"#),
        };
    };
}

fill!(
    PLAY,
    "play",
    "M7.2 4.6C7.2 3.8 8.1 3.3 8.8 3.7L19.6 10.6C20.3 11 20.3 12 19.6 12.4L8.8 19.3C8.1 19.7 7.2 19.2 7.2 18.4Z"
);
fill!(
    PAUSE,
    "pause",
    "M6.5 4.5H9.5C10.1 4.5 10.5 4.9 10.5 5.5V18.5C10.5 19.1 10.1 19.5 9.5 19.5H6.5C5.9 19.5 5.5 19.1 5.5 18.5V5.5C5.5 4.9 5.9 4.5 6.5 4.5ZM14.5 4.5H17.5C18.1 4.5 18.5 4.9 18.5 5.5V18.5C18.5 19.1 18.1 19.5 17.5 19.5H14.5C13.9 19.5 13.5 19.1 13.5 18.5V5.5C13.5 4.9 13.9 4.5 14.5 4.5Z"
);
fill!(
    NEXT,
    "next",
    "M3.5 6.2C3.5 5.5 4.3 5 4.9 5.4L12 10.2V6.2C12 5.5 12.8 5 13.4 5.4L20.6 10.3C21.1 10.7 21.1 11.4 20.6 11.8L13.4 16.7C12.8 17.1 12 16.6 12 15.9V11.9L4.9 16.7C4.3 17.1 3.5 16.6 3.5 15.9Z"
);
fill!(
    PREV,
    "prev",
    "M20.5 6.2C20.5 5.5 19.7 5 19.1 5.4L12 10.2V6.2C12 5.5 11.2 5 10.6 5.4L3.4 10.3C2.9 10.7 2.9 11.4 3.4 11.8L10.6 16.7C11.2 17.1 12 16.6 12 15.9V11.9L19.1 16.7C19.7 17.1 20.5 16.6 20.5 15.9Z"
);
stroke!(
    INFINITY,
    "autoplay",
    "M12 12C9 8 8 6.8 5.8 6.8C0.6 6.8 0.6 17.2 5.8 17.2C10.3 17.2 13.7 6.8 18.2 6.8C23.4 6.8 23.4 17.2 18.2 17.2C16 17.2 15 16 12 12Z"
);
stroke!(
    SHUFFLE,
    "shuffle",
    "M3 7H6.5C8.2 7 9.2 7.8 10.2 9.2L13.8 14.8C14.8 16.2 15.8 17 17.5 17H21M18 4L21 7L18 10M3 17H6.5C8.2 17 9.2 16.2 10.2 14.8M13.8 9.2C14.8 7.8 15.8 7 17.5 7H21M18 14L21 17L18 20"
);
stroke!(
    REPEAT,
    "repeat",
    "M17 3L20 6L17 9M4 11V10C4 7.8 5.8 6 8 6H20M7 21L4 18L7 15M20 13V14C20 16.2 18.2 18 16 18H4"
);
stroke!(
    REPEAT_ONE,
    "repeat-one",
    "M17 3L20 6L17 9M4 11V10C4 7.8 5.8 6 8 6H20M7 21L4 18L7 15M20 13V14C20 16.2 18.2 18 16 18H4M11.2 10.2L12.6 9.4V14.6"
);
stroke!(
    HOME,
    "home",
    "M4 10.5L12 4L20 10.5V19C20 19.6 19.6 20 19 20H15V14.5H9V20H5C4.4 20 4 19.6 4 19Z"
);
fill!(
    STAR,
    "star",
    "M12 4.8L14.2 9.3L19.1 9.9L15.4 13.3L16.4 18.2L12 15.7L7.6 18.2L8.6 13.3L4.9 9.9L9.8 9.3Z"
);
stroke!(
    RADIO,
    "radio",
    "M4.5 9.5C6.6 7.2 9.2 6 12 6C14.8 6 17.4 7.2 19.5 9.5M7.2 12.2C8.5 10.8 10.2 10 12 10C13.8 10 15.5 10.8 16.8 12.2M12 14.2V20.2M9.2 20.2H14.8"
);
stroke!(
    SEARCH,
    "search",
    "M10.8 18.1C14.8 18.1 18.1 14.8 18.1 10.8C18.1 6.8 14.8 3.5 10.8 3.5C6.8 3.5 3.5 6.8 3.5 10.8C3.5 14.8 6.8 18.1 10.8 18.1ZM16 16L20.5 20.5"
);
stroke!(
    CLOCK,
    "clock",
    "M12 21C17 21 21 17 21 12C21 7 17 3 12 3C7 3 3 7 3 12C3 17 7 21 12 21ZM12 7.5V12L15 14"
);
stroke!(
    ALBUM,
    "album",
    "M12 21C17 21 21 17 21 12C21 7 17 3 12 3C7 3 3 7 3 12C3 17 7 21 12 21ZM12 14.2C13.2 14.2 14.2 13.2 14.2 12C14.2 10.8 13.2 9.8 12 9.8C10.8 9.8 9.8 10.8 9.8 12C9.8 13.2 10.8 14.2 12 14.2Z"
);
stroke!(
    NOTE,
    "note",
    "M9 18.5C9 20 7.9 21 6.5 21C5.1 21 4 20 4 18.5C4 17 5.1 16 6.5 16C7.9 16 9 17 9 18.5ZM9 18.5V5.5L20 3V16M20 16C20 17.5 18.9 18.5 17.5 18.5C16.1 18.5 15 17.5 15 16C15 14.5 16.1 13.5 17.5 13.5C18.9 13.5 20 14.5 20 16Z"
);
stroke!(
    PLAYLIST,
    "playlist",
    "M4 6H16M4 11H16M4 16H10M15 19.5V13.5L20 16.5Z"
);
stroke!(
    ARTIST,
    "artist",
    "M15.2 8.5C15.2 10.3 13.8 11.7 12 11.7C10.2 11.7 8.8 10.3 8.8 8.5C8.8 6.7 10.2 5.3 12 5.3C13.8 5.3 15.2 6.7 15.2 8.5ZM6.8 19.2C7.6 15.6 9.4 14 12 14C14.6 14 16.4 15.6 17.2 19.2"
);
fill!(
    MADE,
    "made",
    "M12 4.8L13.9 9.4H18.7L14.8 12.3L16.2 17.2L12 14.4L7.8 17.2L9.2 12.3L5.3 9.4H10.1Z"
);
// Filled cog, not a stroked zigzag. A 1.9 stroke over teeth only ~2 units deep
// closes every valley, so at the sidebar's 15.5 pt the gear painted as a ring.
pub static SETTINGS: Icon = Icon {
    name: "settings",
    view: 24.0,
    body: concat!(
        r#"<path fill="currentColor" fill-rule="evenodd" d=""#,
        "M10.1 6.9L10.4 2.7L13.6 2.7L13.9 6.9L15.4 7.8L19.2 6L20.8 8.7L17.3 11.1L17.3 12.9L20.8 15.3L19.2 18L15.4 16.2L13.9 17.1L13.6 21.3L10.4 21.3L10.1 17.1L8.6 16.2L4.8 18L3.2 15.3L6.7 12.9L6.7 11.1L3.2 8.7L4.8 6L8.6 7.8Z",
        "M12 9C13.7 9 15 10.3 15 12C15 13.7 13.7 15 12 15C10.3 15 9 13.7 9 12C9 10.3 10.3 9 12 9Z",
        r#""/>"#,
    ),
};
stroke!(
    SIDEBAR,
    "sidebar",
    "M5 4H19C20.1 4 21 4.9 21 6V18C21 19.1 20.1 20 19 20H5C3.9 20 3 19.1 3 18V6C3 4.9 3.9 4 5 4ZM9.5 4V20"
);
stroke!(BACK, "back", "M15 5L8 12L15 19");
stroke!(FORWARD, "forward", "M9 5L16 12L9 19");
stroke!(DOWNLOAD, "download", "M12 3v12M7 10l5 5 5-5M4 16v4h16v-4");
stroke!(CHEVRON_DOWN, "chevron-down", "M5 9L12 16L19 9");
stroke!(CHEVRON_RIGHT, "chevron-right", "M9.5 6L15.5 12L9.5 18");
stroke!(
    LYRICS,
    "lyrics",
    "M4 5.5C4 4.7 4.7 4 5.5 4H18.5C19.3 4 20 4.7 20 5.5V15C20 15.8 19.3 16.5 18.5 16.5H10L6 20V16.5H5.5C4.7 16.5 4 15.8 4 15ZM8 8.5H16M8 12H13"
);
stroke!(
    QUEUE,
    "queue",
    "M4 6H20M4 11H20M4 16H12M16 14.5V20.5M19 17.5H13"
);
stroke!(
    VOLUME,
    "volume",
    "M4 9.5H7.5L12 5.5V18.5L7.5 14.5H4ZM15.5 9C16.4 9.8 17 10.8 17 12C17 13.2 16.4 14.2 15.5 15M18.2 6.5C19.9 7.9 21 9.8 21 12C21 14.2 19.9 16.1 18.2 17.5"
);
stroke!(
    VOLUME_LOW,
    "volume-low",
    "M4 9.5H7.5L12 5.5V18.5L7.5 14.5H4ZM15.5 9C16.4 9.8 17 10.8 17 12C17 13.2 16.4 14.2 15.5 15"
);
stroke!(GRIP, "grip", "M5 9H19M5 15H19");
// Filled discs. A 0.1-unit stroke with a round cap is under a pixel at 14 pt
// (max coverage 10/255 at 11 px) so the button painted blank.
pub static MORE: Icon = Icon {
    name: "more",
    view: 24.0,
    body: r#"<circle cx="5.5" cy="12" r="1.7" fill="currentColor"/><circle cx="12" cy="12" r="1.7" fill="currentColor"/><circle cx="18.5" cy="12" r="1.7" fill="currentColor"/>"#,
};
stroke!(CLOSE, "close", "M6 6L18 18M18 6L6 18");
stroke!(
    EXPAND,
    "expand",
    "M14 4H20V10M10 20H4V14M20 4L13.5 10.5M4 20L10.5 13.5"
);
stroke!(CHECK, "check", "M5 12.5L10 17.5L19 7");
stroke!(PLUS, "plus", "M12 6V18M6 12H18");
stroke!(
    LOCK,
    "lock",
    "M7 10.5V8C7 5.2 9.2 3 12 3C14.8 3 17 5.2 17 8V10.5M6 10.5H18C18.6 10.5 19 10.9 19 11.5V20C19 20.6 18.6 21 18 21H6C5.4 21 5 20.6 5 20V11.5C5 10.9 5.4 10.5 6 10.5Z"
);
// Filled bars, not hairline strokes. `V12.01` round caps vanish at the 10.5 pt
// badge, and a 1.9 stroke on 4-unit centres merges the rest into one peak.
fill!(
    WAVE,
    "wave",
    "M2.4 9.6H4.8V14.4H2.4ZM8 6.4H10.4V17.6H8ZM13.6 4.2H16V19.8H13.6ZM19.2 7.6H21.6V16.4H19.2Z"
);
fill!(
    DOLBY,
    "dolby",
    "M3 5H5.5C9 5 11 8 11 12C11 16 9 19 5.5 19H3ZM21 5H18.5C15 5 13 8 13 12C13 16 15 19 18.5 19H21Z"
);
pub static AIRPLAY: Icon = Icon {
    name: "airplay",
    view: 24.0,
    body: concat!(
        r#"<path d="M5.7 15.6A7.5 7.5 0 1 1 18.3 15.6M8.5 13.8A4.2 4.2 0 1 1 15.5 13.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
        r#"<path d="M12 13.8L16.3 19.5H7.7Z" fill="currentColor"/>"#,
    ),
};
pub static SLIDERS: Icon = Icon {
    name: "sliders",
    view: 24.0,
    body: concat!(
        r#"<path d="M6 4.5V10.5M6 15.5V19.5M12 4.5V7.5M12 12.5V19.5M18 4.5V13.5M18 18.5V19.5" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/>"#,
        r#"<circle cx="6" cy="13" r="2.1" fill="currentColor"/>"#,
        r#"<circle cx="12" cy="10" r="2.1" fill="currentColor"/>"#,
        r#"<circle cx="18" cy="16" r="2.1" fill="currentColor"/>"#,
    ),
};
stroke!(
    PIN,
    "pin",
    "M8.5 4.5H15.5M10 4.5V10L7.5 13.5H16.5L14 10V4.5M12 13.5V20"
);
stroke!(
    MINI_STRIP,
    "mini-strip",
    "M4 8.5C4 7.7 4.7 7 5.5 7H18.5C19.3 7 20 7.7 20 8.5V15.5C20 16.3 19.3 17 18.5 17H5.5C4.7 17 4 16.3 4 15.5ZM9.5 7V17"
);
stroke!(
    MINI_SQUARE,
    "mini-square",
    "M5 5.5C5 4.7 5.7 4 6.5 4H17.5C18.3 4 19 4.7 19 5.5V18.5C19 19.3 18.3 20 17.5 20H6.5C5.7 20 5 19.3 5 18.5ZM5 15H19"
);

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;

// Audio output kinds (playbar Audio Output popover, Settings → Playback).
stroke!(
    SPEAKER,
    "speaker",
    "M7.5 3.5H16.5C17.6 3.5 18.5 4.4 18.5 5.5V18.5C18.5 19.6 17.6 20.5 16.5 20.5H7.5C6.4 20.5 5.5 19.6 5.5 18.5V5.5C5.5 4.4 6.4 3.5 7.5 3.5ZM15 14.5A3 3 0 1 1 9 14.5A3 3 0 1 1 15 14.5ZM12.9 8A0.9 0.9 0 1 1 11.1 8A0.9 0.9 0 1 1 12.9 8Z"
);
stroke!(
    HEADPHONES,
    "headphones",
    "M4.5 15.5V12A7.5 7.5 0 0 1 19.5 12V15.5M4.5 14.5H6.5C7.3 14.5 8 15.2 8 16V18.5C8 19.3 7.3 20 6.5 20H6C5.2 20 4.5 19.3 4.5 18.5ZM19.5 14.5H17.5C16.7 14.5 16 15.2 16 16V18.5C16 19.3 16.7 20 17.5 20H18C18.8 20 19.5 19.3 19.5 18.5Z"
);
stroke!(
    DISPLAY,
    "display",
    "M4.5 4.5H19.5C20.3 4.5 21 5.2 21 6V15C21 15.8 20.3 16.5 19.5 16.5H4.5C3.7 16.5 3 15.8 3 15V6C3 5.2 3.7 4.5 4.5 4.5ZM12 16.5V19.5M8.5 19.5H15.5"
);
stroke!(
    DAC,
    "dac",
    "M8 3.5H16C16.8 3.5 17.5 4.2 17.5 5V15C17.5 15.8 16.8 16.5 16 16.5H8C7.2 16.5 6.5 15.8 6.5 15V5C6.5 4.2 7.2 3.5 8 3.5ZM13.6 11.5A1.6 1.6 0 1 1 10.4 11.5A1.6 1.6 0 1 1 13.6 11.5ZM10 7H14M12 16.5V20.5"
);
stroke!(
    BLUETOOTH,
    "bluetooth",
    "M7 7.5L17 16.5L12 20.5V3.5L17 7.5L7 16.5"
);
