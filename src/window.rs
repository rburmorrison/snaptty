//! Window chrome geometry and color resolution.

mod generic;
mod linux;
mod listing;
mod macos;
mod palette;
mod teletype;
mod types;
mod windows;

pub use listing::{
    WindowThemeListStyle, format_window_theme_list, format_window_theme_list_with_style,
};
pub use types::{
    ControlAlignment, ControlHorizontalAnchor, ShadowSpec, TeletypeBezelSpec, TitleAlignment,
    TitlebarLayout, WindowChrome, WindowChromeColors, WindowControlGlyph, WindowControlShape,
    WindowFrameLayout, WindowMetrics, WindowThemeInfo, WindowsTabStripSpec,
};

use crate::cli::{WindowMode, WindowTheme};
use crate::theme::ColorTheme;
pub use crate::theme::ResolvedWindowMode;

/// Built-in window chrome themes and their implementation status.
pub const WINDOW_THEMES: [WindowThemeInfo; 5] = [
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
        implemented: true,
    },
    WindowThemeInfo {
        theme: WindowTheme::Windows,
        name: "windows",
        description: "Windows Terminal style with active tab strip and right caption controls",
        implemented: true,
    },
    WindowThemeInfo {
        theme: WindowTheme::Linux,
        name: "linux",
        description: "GNOME / Adwaita headerbar style with Linux window controls",
        implemented: true,
    },
    WindowThemeInfo {
        theme: WindowTheme::Teletype,
        name: "teletype",
        description: "Matte hardware bezel with recessed screen well and SNAPTTY branding",
        implemented: true,
    },
];

/// Resolves window chrome geometry and colors for the requested theme, mode, and color palette.
pub fn resolve_window_chrome(
    window_theme: WindowTheme,
    window_mode: WindowMode,
    color_theme: &ColorTheme,
) -> anyhow::Result<WindowChrome> {
    Ok(resolve_window_chrome_infallible(
        window_theme,
        window_mode,
        color_theme,
    ))
}

pub(super) fn resolve_window_chrome_infallible(
    window_theme: WindowTheme,
    window_mode: WindowMode,
    color_theme: &ColorTheme,
) -> WindowChrome {
    match window_theme {
        WindowTheme::Generic => generic::build_chrome(window_mode, color_theme),
        WindowTheme::Macos => macos::build_chrome(window_mode, color_theme),
        WindowTheme::Windows => windows::build_chrome(window_mode, color_theme),
        WindowTheme::Linux => linux::build_chrome(window_mode, color_theme),
        WindowTheme::Teletype => teletype::build_chrome(window_mode, color_theme),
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

    fn strip_ansi_csi(input: &str) -> String {
        let mut stripped = String::with_capacity(input.len());
        let mut chars = input.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' && chars.peek() == Some(&'[') {
                chars.next();
                for seq_ch in chars.by_ref() {
                    if ('@'..='~').contains(&seq_ch) {
                        break;
                    }
                }
            } else {
                stripped.push(ch);
            }
        }
        stripped
    }

    #[test]
    fn all_platform_window_themes_resolve_and_plain_listing_formats_cleanly() {
        let dark = bundled_palette("default-dark");

        for theme in [
            WindowTheme::Generic,
            WindowTheme::Macos,
            WindowTheme::Windows,
            WindowTheme::Linux,
            WindowTheme::Teletype,
        ] {
            let chrome = resolve_window_chrome(theme, WindowMode::Auto, &dark)
                .expect("window theme should resolve");
            assert_eq!(chrome.theme, theme);
        }

        let listed = format_window_theme_list();
        assert!(!listed.contains('\x1b'), "{listed}");
        assert!(
            listed.starts_with("Window Themes (5) [auto, light, dark]\n"),
            "{listed}"
        );
        assert!(listed.contains("  generic   default  "), "{listed}");
        for entry in WINDOW_THEMES {
            assert!(listed.contains(entry.name), "{listed}");
            assert!(listed.contains(entry.description), "{listed}");
        }
    }

    #[test]
    fn ansi_window_theme_listing_renders_aligned_truecolor_cards() {
        use unicode_width::UnicodeWidthStr as _;

        let ansi = format_window_theme_list_with_style(WindowThemeListStyle::AnsiColor);
        assert!(
            ansi.starts_with(
                "\x1b[1;36mWindow Themes\x1b[0m \x1b[2m(5 · modes: auto, light, dark)\x1b[0m\n"
            ),
            "{ansi}"
        );

        // macOS traffic-light RGB fills come from real chrome controls.
        assert!(ansi.contains("38;2;255;95;87"), "{ansi}");
        assert!(ansi.contains("38;2;254;188;46"), "{ansi}");
        assert!(ansi.contains("38;2;40;200;64"), "{ansi}");

        let plain = strip_ansi_csi(&ansi);
        assert!(plain.contains("generic  default"), "{plain}");
        assert!(plain.contains("SNAPTTY"), "{plain}");
        assert!(
            plain.contains("title: centered · controls: none · modes: dark / light"),
            "{plain}"
        );
        assert!(
            plain.contains("title: centered · controls: left · modes: dark / light"),
            "{plain}"
        );
        assert!(
            plain.contains("title: left tab · controls: right · modes: dark / light"),
            "{plain}"
        );
        assert!(
            plain.contains("title: centered · controls: right · modes: dark / light"),
            "{plain}"
        );
        for entry in WINDOW_THEMES {
            assert!(plain.contains(entry.name), "{plain}");
            assert!(plain.contains(entry.description), "{plain}");
        }

        let mut frame_line_count = 0usize;
        for line in plain.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with('╭') {
                let end = line.find('╮').expect("closing top-right corner");
                let frame_slice = &line[..end + '╮'.len_utf8()];
                assert_eq!(frame_slice.width(), 27, "misaligned top border: {line}");
                frame_line_count += 1;
            } else if trimmed.starts_with('│') {
                let first = line.find('│').expect("left border");
                let rest = &line[first + '│'.len_utf8()..];
                let second = rest.find('│').expect("right border");
                let frame_slice = &line[..first + '│'.len_utf8() + second + '│'.len_utf8()];
                assert_eq!(frame_slice.width(), 27, "misaligned body row: {line}");
                frame_line_count += 1;
            } else if trimmed.starts_with('╰') {
                let end = line.find('╯').expect("closing bottom-right corner");
                let frame_slice = &line[..end + '╯'.len_utf8()];
                assert_eq!(frame_slice.width(), 27, "misaligned bottom border: {line}");
                frame_line_count += 1;
            }
        }
        assert_eq!(frame_line_count, 20);
    }

    #[test]
    fn macos_chrome_has_traffic_lights_centered_semibold_title_and_dark_highlight() {
        let dark = bundled_palette("default-dark");
        let dark_chrome = resolve_window_chrome(WindowTheme::Macos, WindowMode::Auto, &dark)
            .expect("macos dark chrome resolves");
        assert_eq!(dark_chrome.mode, ResolvedWindowMode::Dark);
        assert_eq!(dark_chrome.title_alignment, TitleAlignment::Centered);
        assert_eq!(dark_chrome.control_alignment, ControlAlignment::Left);
        assert_eq!(dark_chrome.controls.len(), 3);
        assert_eq!(
            dark_chrome.titlebar,
            TitlebarLayout::Standard {
                title_font_weight: 600,
                title_horizontal_clearance_pixels: 76.0,
            }
        );
        assert!(dark_chrome.colors.inner_highlight.is_some());
        assert!((dark_chrome.metrics.minimum_width_pixels - 260.0).abs() < 1e-9);

        let light = bundled_palette("default-light");
        let light_chrome = resolve_window_chrome(WindowTheme::Macos, WindowMode::Auto, &light)
            .expect("macos light chrome resolves");
        assert_eq!(light_chrome.mode, ResolvedWindowMode::Light);
        assert!(light_chrome.colors.inner_highlight.is_none());

        let forced_light = resolve_window_chrome(WindowTheme::Macos, WindowMode::Light, &dark)
            .expect("macos forced light resolves");
        assert_eq!(
            forced_light.colors.titlebar_background,
            RgbColor::new(0xe8, 0xe8, 0xea)
        );
        assert_eq!(forced_light.colors.terminal_background, dark.background);
    }

    #[test]
    fn windows_chrome_preserves_strip_polarity_and_caption_controls() {
        let dark = bundled_palette("default-dark");
        let dark_chrome = resolve_window_chrome(WindowTheme::Windows, WindowMode::Auto, &dark)
            .expect("windows dark chrome resolves");
        assert_eq!(dark_chrome.mode, ResolvedWindowMode::Dark);
        assert_eq!(dark_chrome.title_alignment, TitleAlignment::Left);
        assert_eq!(dark_chrome.control_alignment, ControlAlignment::Right);
        assert_eq!(dark_chrome.controls.len(), 3);
        assert!((dark_chrome.metrics.corner_radius_pixels - 8.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.minimum_width_pixels - 320.0).abs() < 1e-9);

        let TitlebarLayout::WindowsTabStrip(dark_spec) = dark_chrome.titlebar else {
            panic!("expected WindowsTabStrip titlebar");
        };
        assert!(
            dark_chrome.colors.titlebar_background.relative_luminance()
                > dark_spec.tab_background.relative_luminance(),
            "expected lighter tab strip than active tab in dark mode"
        );
        assert!((dark_spec.tab_max_width_pixels - 380.0).abs() < 1e-9);

        let light = bundled_palette("default-light");
        let light_chrome = resolve_window_chrome(WindowTheme::Windows, WindowMode::Auto, &light)
            .expect("windows light chrome resolves");
        let TitlebarLayout::WindowsTabStrip(light_spec) = light_chrome.titlebar else {
            panic!("expected WindowsTabStrip titlebar");
        };
        assert!(
            light_chrome.colors.titlebar_background.relative_luminance()
                < light_spec.tab_background.relative_luminance(),
            "expected darker tab strip than active tab in light mode"
        );

        let forced_dark = resolve_window_chrome(WindowTheme::Windows, WindowMode::Dark, &light)
            .expect("windows forced dark resolves");
        assert_eq!(
            forced_dark.colors.titlebar_background,
            RgbColor::new(0x2c, 0x2c, 0x2c)
        );
        let TitlebarLayout::WindowsTabStrip(forced_spec) = forced_dark.titlebar else {
            panic!("expected WindowsTabStrip titlebar");
        };
        assert_eq!(forced_spec.tab_background, RgbColor::new(0x0c, 0x0c, 0x0c));
    }

    #[test]
    fn linux_chrome_has_three_circular_controls_and_bold_centered_title() {
        let dark = bundled_palette("default-dark");
        let dark_chrome = resolve_window_chrome(WindowTheme::Linux, WindowMode::Auto, &dark)
            .expect("linux dark chrome resolves");
        assert_eq!(dark_chrome.mode, ResolvedWindowMode::Dark);
        assert_eq!(dark_chrome.title_alignment, TitleAlignment::Centered);
        assert_eq!(dark_chrome.control_alignment, ControlAlignment::Right);
        assert_eq!(dark_chrome.controls.len(), 3);
        assert!((dark_chrome.metrics.corner_radius_pixels - 12.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.titlebar_height_pixels - 42.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.minimum_width_pixels - 280.0).abs() < 1e-9);
        assert_eq!(
            dark_chrome.titlebar,
            TitlebarLayout::Standard {
                title_font_weight: 700,
                title_horizontal_clearance_pixels: 104.0,
            }
        );

        let light = bundled_palette("default-light");
        let forced_dark = resolve_window_chrome(WindowTheme::Linux, WindowMode::Dark, &light)
            .expect("linux forced dark resolves");
        assert_eq!(
            forced_dark.colors.titlebar_background,
            RgbColor::new(0x30, 0x30, 0x30)
        );
    }

    #[test]
    fn platform_themes_maintain_wcag_aa_contrast_across_palettes_and_modes() {
        let dark = bundled_palette("default-dark");
        let light = bundled_palette("default-light");
        let accented_dark = parse_kitty_theme(indoc! {"
            foreground #f8f8f2
            background #282a36
            tab_bar_background #21222c
            active_border_color #bd93f9
        "})
        .expect("accented dark parses");

        for theme in [
            WindowTheme::Macos,
            WindowTheme::Windows,
            WindowTheme::Linux,
            WindowTheme::Teletype,
        ] {
            for (palette, mode) in [
                (&dark, WindowMode::Auto),
                (&dark, WindowMode::Light),
                (&light, WindowMode::Auto),
                (&light, WindowMode::Dark),
                (&accented_dark, WindowMode::Auto),
            ] {
                let chrome =
                    resolve_window_chrome(theme, mode, palette).expect("platform chrome resolves");

                match &chrome.titlebar {
                    TitlebarLayout::Standard { .. } => {
                        let title_contrast = chrome
                            .colors
                            .title_text
                            .contrast_ratio(chrome.colors.titlebar_background);
                        assert!(
                            title_contrast >= 4.5,
                            "{theme:?} {mode:?} title contrast {title_contrast:.2} < 4.5"
                        );
                    }
                    TitlebarLayout::WindowsTabStrip(spec) => {
                        let tab_contrast = spec.tab_text.contrast_ratio(spec.tab_background);
                        assert!(
                            tab_contrast >= 4.5,
                            "Windows {mode:?} tab contrast {tab_contrast:.2} < 4.5"
                        );
                        let accessory_contrast = spec
                            .strip_accessory_color
                            .contrast_ratio(chrome.colors.titlebar_background);
                        assert!(
                            accessory_contrast >= 4.5,
                            "Windows {mode:?} strip accessory contrast {accessory_contrast:.2} < 4.5"
                        );
                    }
                    TitlebarLayout::TeletypeBezel(spec) => {
                        let title_contrast =
                            chrome.colors.title_text.contrast_ratio(spec.nameplate_fill);
                        assert!(
                            title_contrast >= 4.5,
                            "Teletype {mode:?} nameplate title contrast {title_contrast:.2} < 4.5"
                        );
                        let brand_contrast = spec
                            .brand_text_color
                            .contrast_ratio(chrome.colors.titlebar_background);
                        assert!(
                            brand_contrast >= 4.5,
                            "Teletype {mode:?} SNAPTTY brand contrast {brand_contrast:.2} < 4.5"
                        );
                    }
                }

                for control in &chrome.controls {
                    match control {
                        WindowControlShape::Circle { .. } => {}
                        WindowControlShape::CircularIconButton {
                            background,
                            glyph_color,
                            ..
                        } => {
                            let contrast = glyph_color.contrast_ratio(*background);
                            assert!(
                                contrast >= 4.5,
                                "{theme:?} {mode:?} circular icon contrast {contrast:.2} < 4.5"
                            );
                        }
                        WindowControlShape::FlatIconButton { glyph_color, .. } => {
                            let contrast =
                                glyph_color.contrast_ratio(chrome.colors.titlebar_background);
                            assert!(
                                contrast >= 4.5,
                                "{theme:?} {mode:?} flat icon contrast {contrast:.2} < 4.5"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn teletype_chrome_has_recessed_bezel_brand_and_neutral_fallbacks() {
        let dark = bundled_palette("default-dark");
        let dark_chrome = resolve_window_chrome(WindowTheme::Teletype, WindowMode::Auto, &dark)
            .expect("teletype dark chrome resolves");
        assert_eq!(dark_chrome.mode, ResolvedWindowMode::Dark);
        assert_eq!(dark_chrome.title_alignment, TitleAlignment::Centered);
        assert_eq!(dark_chrome.control_alignment, ControlAlignment::None);
        assert_eq!(dark_chrome.controls, Vec::new());
        assert!(dark_chrome.colors.inner_highlight.is_some());
        assert!((dark_chrome.metrics.corner_radius_pixels - 14.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.titlebar_height_pixels - 42.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.content_padding_left_pixels - 27.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.content_padding_bottom_pixels - 25.0).abs() < 1e-9);
        assert!((dark_chrome.metrics.minimum_width_pixels - 320.0).abs() < 1e-9);

        let TitlebarLayout::TeletypeBezel(dark_spec) = dark_chrome.titlebar else {
            panic!("expected TeletypeBezel titlebar");
        };
        assert!((dark_spec.bezel_thickness_pixels - 11.0).abs() < 1e-9);
        assert!((dark_spec.well_corner_radius_pixels - 6.0).abs() < 1e-9);
        assert_eq!(dark_spec.led_color, dark.ansi[2]);

        let light = bundled_palette("default-light");
        let light_chrome = resolve_window_chrome(WindowTheme::Teletype, WindowMode::Auto, &light)
            .expect("teletype light chrome resolves");
        assert_eq!(light_chrome.mode, ResolvedWindowMode::Light);
        let TitlebarLayout::TeletypeBezel(light_spec) = light_chrome.titlebar else {
            panic!("expected TeletypeBezel titlebar");
        };
        assert_ne!(light_spec.keycap_base_fill, light_spec.keycap_top_fill);

        let forced_light = resolve_window_chrome(WindowTheme::Teletype, WindowMode::Light, &dark)
            .expect("teletype forced light resolves");
        assert_eq!(
            forced_light.colors.titlebar_background,
            RgbColor::new(0xdc, 0xd9, 0xd5)
        );
        assert_eq!(forced_light.colors.terminal_background, dark.background);

        let forced_dark = resolve_window_chrome(WindowTheme::Teletype, WindowMode::Dark, &light)
            .expect("teletype forced dark resolves");
        assert_eq!(
            forced_dark.colors.titlebar_background,
            RgbColor::new(0x3a, 0x39, 0x36)
        );
        assert_eq!(forced_dark.colors.terminal_background, light.background);
    }
}
