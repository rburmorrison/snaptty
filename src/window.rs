//! Window chrome geometry and color resolution.

mod generic;
mod types;

use std::fmt::Write as _;

pub use types::{
    ControlAlignment, ShadowSpec, TitleAlignment, WindowChrome, WindowChromeColors,
    WindowControlShape, WindowFrameLayout, WindowMetrics, WindowThemeInfo,
};

use crate::cli::{WindowMode, WindowTheme};
use crate::theme::ColorTheme;
pub use crate::theme::ResolvedWindowMode;

/// Built-in window chrome themes and their implementation status.
pub const WINDOW_THEMES: [WindowThemeInfo; 4] = [
    WindowThemeInfo {
        theme: WindowTheme::Generic,
        name: "generic",
        description: "Clean, platform-neutral window frame with a centered titlebar",
        implemented: true,
    },
    WindowThemeInfo {
        theme: WindowTheme::Macos,
        name: "macos",
        description: "macOS terminal style with traffic-light controls and centered titlebar",
        implemented: false,
    },
    WindowThemeInfo {
        theme: WindowTheme::Windows,
        name: "windows",
        description: "Windows Terminal style with caption controls on the right",
        implemented: false,
    },
    WindowThemeInfo {
        theme: WindowTheme::Linux,
        name: "linux",
        description: "GNOME / Adwaita headerbar style with Linux window controls",
        implemented: false,
    },
];

/// Resolves window chrome geometry and colors for the requested theme, mode, and color palette.
///
/// # Errors
///
/// Returns an error if `window_theme` is not yet implemented.
pub fn resolve_window_chrome(
    window_theme: WindowTheme,
    window_mode: WindowMode,
    color_theme: &ColorTheme,
) -> anyhow::Result<WindowChrome> {
    match window_theme {
        WindowTheme::Generic => Ok(generic::build_chrome(window_mode, color_theme)),
        WindowTheme::Macos | WindowTheme::Windows | WindowTheme::Linux => {
            let name = window_theme_name(window_theme);
            anyhow::bail!(
                "Window theme `{name}` is not implemented yet (currently available: `generic`)"
            );
        }
    }
}

/// Formats built-in window themes and their availability for `--list-window-themes`.
#[must_use]
pub fn format_window_theme_list() -> String {
    let name_width = WINDOW_THEMES
        .iter()
        .map(|entry| entry.name.len())
        .max()
        .unwrap_or(0);
    let status_width = WINDOW_THEMES
        .iter()
        .map(|entry| availability_label(entry.implemented).len())
        .max()
        .unwrap_or(0);

    let mut output = String::new();
    for entry in WINDOW_THEMES {
        let status = availability_label(entry.implemented);
        let _ = writeln!(
            output,
            "{:<name_width$}  {:<status_width$}  {}",
            entry.name, status, entry.description
        );
    }

    output
}

const fn window_theme_name(theme: WindowTheme) -> &'static str {
    match theme {
        WindowTheme::Generic => "generic",
        WindowTheme::Macos => "macos",
        WindowTheme::Windows => "windows",
        WindowTheme::Linux => "linux",
    }
}

const fn availability_label(implemented: bool) -> &'static str {
    if implemented {
        "available"
    } else {
        "not yet implemented"
    }
}

#[cfg(test)]
mod tests {
    use indoc::indoc;

    use super::*;
    use crate::theme::{RgbColor, find_bundled_theme, parse_kitty_theme};

    fn bundled_palette(name: &str) -> ColorTheme {
        let bundled = find_bundled_theme(name).expect("bundled theme exists");
        parse_kitty_theme(bundled.contents).expect("bundled theme parses")
    }

    #[test]
    fn generic_chrome_omits_controls_and_centers_title() {
        let dark = bundled_palette("default-dark");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &dark)
            .expect("generic chrome resolves");

        assert_eq!(chrome.theme, WindowTheme::Generic);
        assert_eq!(chrome.mode, ResolvedWindowMode::Dark);
        assert_eq!(chrome.title_alignment, TitleAlignment::Centered);
        assert_eq!(chrome.control_alignment, ControlAlignment::None);
        assert_eq!(chrome.controls, Vec::new());

        let narrow_layout = chrome.layout_for_viewport(100.0, 200.0);
        assert!((narrow_layout.frame_width_pixels - 240.0).abs() < 1e-9);
        assert!((narrow_layout.frame_height_pixels - 264.0).abs() < 1e-9);
        assert!((narrow_layout.viewport_origin_x_pixels - 16.0).abs() < 1e-9);
        assert!((narrow_layout.viewport_origin_y_pixels - 48.0).abs() < 1e-9);

        let wide_layout = chrome.layout_for_viewport(500.0, 200.0);
        assert!((wide_layout.frame_width_pixels - 532.0).abs() < 1e-9);
    }

    #[test]
    fn generic_chrome_harmonizes_matching_mode_and_uses_kitty_accents() {
        let accented_dark = parse_kitty_theme(indoc! {"
            foreground #f8f8f2
            background #282a36
            tab_bar_background #21222c
            active_border_color #bd93f9
        "})
        .expect("accented dark parses");

        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &accented_dark)
            .expect("accented dark resolves");
        assert_eq!(chrome.mode, ResolvedWindowMode::Dark);
        assert_eq!(
            chrome.colors.titlebar_background,
            RgbColor::new(0x21, 0x22, 0x2c)
        );
        assert_eq!(
            chrome.colors.border,
            RgbColor::new(0x21, 0x22, 0x2c).blend(RgbColor::new(0xbd, 0x93, 0xf9), 0.45)
        );
        assert_eq!(chrome.colors.terminal_background, accented_dark.background);

        // Light tab_bar_background on a dark theme is ignored so dark chrome stays dark.
        let mismatched_tab_bar = parse_kitty_theme(indoc! {"
            foreground #dddddd
            background #000000
            tab_bar_background #ffffff
        "})
        .expect("mismatched tab_bar parses");
        let fallback_bar =
            resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &mismatched_tab_bar)
                .expect("chrome resolves");
        assert_eq!(
            fallback_bar.colors.titlebar_background,
            RgbColor::new(0x00, 0x00, 0x00).blend(RgbColor::new(0xff, 0xff, 0xff), 0.08)
        );
    }

    #[test]
    fn generic_chrome_falls_back_to_neutral_palette_when_mode_is_forced_opposite() {
        let dark = bundled_palette("default-dark");
        let forced_light = resolve_window_chrome(WindowTheme::Generic, WindowMode::Light, &dark)
            .expect("forced light resolves");

        assert_eq!(forced_light.mode, ResolvedWindowMode::Light);
        assert_eq!(
            forced_light.colors.titlebar_background,
            RgbColor::new(0xec, 0xec, 0xef)
        );
        assert_eq!(forced_light.colors.terminal_background, dark.background);

        let light = bundled_palette("default-light");
        let forced_dark = resolve_window_chrome(WindowTheme::Generic, WindowMode::Dark, &light)
            .expect("forced dark resolves");

        assert_eq!(forced_dark.mode, ResolvedWindowMode::Dark);
        assert_eq!(
            forced_dark.colors.titlebar_background,
            RgbColor::new(0x1e, 0x1e, 0x22)
        );
        assert_eq!(forced_dark.colors.terminal_background, light.background);
    }

    #[test]
    fn generic_title_text_maintains_wcag_aa_contrast_across_defaults_and_forced_modes() {
        let dark = bundled_palette("default-dark");
        let light = bundled_palette("default-light");

        for (palette, mode) in [
            (&dark, WindowMode::Auto),
            (&dark, WindowMode::Light),
            (&light, WindowMode::Auto),
            (&light, WindowMode::Dark),
        ] {
            let chrome = resolve_window_chrome(WindowTheme::Generic, mode, palette)
                .expect("generic chrome resolves");
            let contrast = chrome
                .colors
                .title_text
                .contrast_ratio(chrome.colors.titlebar_background);
            assert!(
                contrast >= 4.5,
                "title text contrast {contrast:.2} is below WCAG AA 4.5:1 for mode {mode:?}"
            );
        }
    }

    #[test]
    fn unimplemented_window_themes_fail_fast_and_listing_marks_availability() {
        let dark = bundled_palette("default-dark");

        for (theme, expected_name) in [
            (WindowTheme::Macos, "macos"),
            (WindowTheme::Windows, "windows"),
            (WindowTheme::Linux, "linux"),
        ] {
            let error = resolve_window_chrome(theme, WindowMode::Auto, &dark)
                .expect_err("unimplemented window theme should error");
            let message = error.to_string();
            assert!(message.contains(expected_name), "{message}");
            assert!(message.contains("not implemented yet"), "{message}");
        }

        let listed = format_window_theme_list();
        assert!(listed.contains("generic  available"), "{listed}");
        assert!(listed.contains("macos    not yet implemented"), "{listed}");
        assert!(listed.contains("windows  not yet implemented"), "{listed}");
        assert!(listed.contains("linux    not yet implemented"), "{listed}");
    }
}
