use super::types::{ChromeAccentHints, ColorTheme, CursorTextColor, RgbColor};

const DEFAULT_DARK_CONF: &str = include_str!("../../resources/themes/default-dark.conf");
const DEFAULT_LIGHT_CONF: &str = include_str!("../../resources/themes/default-light.conf");

/// Bundled Kitty `.conf` theme embedded in the `snaptty` binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundledTheme {
    /// Theme name recognized by `--theme`.
    pub name: &'static str,
    /// Raw Kitty `.conf` contents.
    pub contents: &'static str,
}

/// Curated themes compiled into `snaptty`.
pub const BUNDLED_THEMES: [BundledTheme; 2] = [
    BundledTheme {
        name: "default-dark",
        contents: DEFAULT_DARK_CONF,
    },
    BundledTheme {
        name: "default-light",
        contents: DEFAULT_LIGHT_CONF,
    },
];

/// Looks up a built-in bundled theme by exact name.
#[must_use]
pub fn find_bundled_theme(name: &str) -> Option<&'static BundledTheme> {
    BUNDLED_THEMES.iter().find(|theme| theme.name == name)
}

/// Returns Kitty's built-in default dark palette used as the fallback base for partial themes.
#[must_use]
pub const fn kitty_default_palette() -> ColorTheme {
    ColorTheme {
        foreground: RgbColor::new(0xdd, 0xdd, 0xdd),
        background: RgbColor::new(0x00, 0x00, 0x00),
        ansi: [
            RgbColor::new(0x00, 0x00, 0x00), // color0
            RgbColor::new(0xcc, 0x04, 0x03), // color1
            RgbColor::new(0x19, 0xcb, 0x00), // color2
            RgbColor::new(0xce, 0xcb, 0x00), // color3
            RgbColor::new(0x0d, 0x73, 0xcc), // color4
            RgbColor::new(0xcb, 0x1e, 0xd1), // color5
            RgbColor::new(0x0d, 0xcd, 0xcd), // color6
            RgbColor::new(0xdd, 0xdd, 0xdd), // color7
            RgbColor::new(0x76, 0x76, 0x76), // color8
            RgbColor::new(0xf2, 0x20, 0x1f), // color9
            RgbColor::new(0x23, 0xfd, 0x00), // color10
            RgbColor::new(0xff, 0xfd, 0x00), // color11
            RgbColor::new(0x1a, 0x8f, 0xff), // color12
            RgbColor::new(0xfd, 0x28, 0xff), // color13
            RgbColor::new(0x14, 0xff, 0xff), // color14
            RgbColor::new(0xff, 0xff, 0xff), // color15
        ],
        cursor: Some(RgbColor::new(0xcc, 0xcc, 0xcc)),
        cursor_text_color: Some(CursorTextColor::Color(RgbColor::new(0x11, 0x11, 0x11))),
        selection_foreground: Some(RgbColor::new(0x00, 0x00, 0x00)),
        selection_background: Some(RgbColor::new(0xff, 0xfa, 0xcd)),
        chrome_accents: ChromeAccentHints {
            active_border_color: None,
            tab_bar_background: None,
        },
    }
}
