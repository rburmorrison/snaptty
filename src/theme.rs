//! Kitty color theme parsing, discovery, and luminance resolution.

mod builtin;
mod io;
mod parser;
mod types;

use std::fmt::Write as _;

pub use builtin::{BUNDLED_THEMES, BundledTheme, find_bundled_theme, kitty_default_palette};
pub use io::{
    ThemeSearchDirs, default_theme_search_dirs, list_themes, list_themes_from, load_theme,
    load_theme_from,
};
pub use parser::parse_kitty_theme;
pub use types::{
    ChromeAccentHints, ColorTheme, CursorTextColor, DiscoveredTheme, LIGHT_LUMINANCE_THRESHOLD,
    LoadedTheme, ResolvedWindowMode, RgbColor, ThemeSource,
};

/// Formats discovered Kitty color themes as aligned lines for `--list-themes`.
#[must_use]
pub fn format_theme_list(themes: &[DiscoveredTheme]) -> String {
    if themes.is_empty() {
        return String::new();
    }

    let name_width = themes
        .iter()
        .map(|theme| theme.name.len())
        .max()
        .unwrap_or(0);

    let mut output = String::new();
    for theme in themes {
        let source_label = match &theme.source {
            ThemeSource::Bundled => String::from("bundled"),
            ThemeSource::SnapttyDir(path) => format!("snaptty ({})", path.display()),
            ThemeSource::KittyDir(path) => format!("kitty ({})", path.display()),
            ThemeSource::DirectFile(path) => format!("file ({})", path.display()),
        };

        let _ = writeln!(output, "{:<name_width$}  {source_label}", theme.name);
    }

    output
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use indoc::indoc;
    use tempfile::TempDir;

    use super::*;
    use crate::cli::WindowMode;
    use crate::theme::io::kitty_themes_dir_from;

    #[test]
    fn rgb_color_parses_short_and_long_hex_and_formats_lowercase() {
        assert_eq!(
            RgbColor::parse_hex("#AbC").expect("short hex"),
            RgbColor::new(0xaa, 0xbb, 0xcc)
        );
        assert_eq!(
            RgbColor::parse_hex(" #1E2f3A ").expect("long hex"),
            RgbColor::new(0x1e, 0x2f, 0x3a)
        );
        assert_eq!(RgbColor::new(0x0a, 0xbc, 0x05).to_hex(), "#0abc05");
        assert_eq!(format!("{}", RgbColor::new(0xff, 0x00, 0x80)), "#ff0080");

        for invalid in [
            "", "ffffff", "#", "#12", "#1234", "#12345", "#1234567", "#gg0000",
        ] {
            assert!(
                RgbColor::parse_hex(invalid).is_err(),
                "expected `{invalid}` to be rejected"
            );
        }
    }

    #[test]
    fn rgb_luminance_contrast_and_blending_behave_as_expected() {
        let black = RgbColor::new(0, 0, 0);
        let white = RgbColor::new(255, 255, 255);

        assert!(black.relative_luminance().abs() < 1e-12);
        assert!((white.relative_luminance() - 1.0).abs() < 1e-12);
        assert!((black.contrast_ratio(white) - 21.0).abs() < 1e-9);
        assert!((white.contrast_ratio(black) - 21.0).abs() < 1e-9);

        assert_eq!(black.blend(white, 0.0), black);
        assert_eq!(black.blend(white, 1.0), white);
        assert_eq!(black.blend(white, -0.5), black);
        assert_eq!(black.blend(white, 1.5), white);
        assert_eq!(
            RgbColor::new(0, 100, 200).blend(RgbColor::new(100, 200, 0), 0.5),
            RgbColor::new(50, 150, 100)
        );
    }

    #[test]
    fn bundled_default_dark_matches_kitty_default_palette_exactly() {
        let bundled = find_bundled_theme("default-dark").expect("default-dark exists");
        let parsed = parse_kitty_theme(bundled.contents).expect("default-dark parses");

        assert_eq!(parsed, kitty_default_palette());
        assert_eq!(parsed.natural_window_mode(), ResolvedWindowMode::Dark);
        assert!(find_bundled_theme("default").is_none());
    }

    #[test]
    fn bundled_default_light_resolves_light_with_readable_contrast() {
        let bundled = find_bundled_theme("default-light").expect("default-light exists");
        let parsed = parse_kitty_theme(bundled.contents).expect("default-light parses");

        assert_eq!(parsed.background, RgbColor::new(0xff, 0xff, 0xff));
        assert_eq!(parsed.natural_window_mode(), ResolvedWindowMode::Light);
        assert!(parsed.foreground.contrast_ratio(parsed.background) >= 12.0);
        for index in [0_u8, 1, 2, 3, 4, 5, 6] {
            let color = parsed.ansi_color(index).expect("valid ansi slot");
            assert!(
                color.contrast_ratio(parsed.background) >= 4.5,
                "default-light color{index} ({color}) lacks 4.5:1 contrast against white"
            );
        }
    }

    #[test]
    fn parser_handles_bom_comments_unknown_keys_none_and_partial_overlays() {
        let input = indoc! {"
            \u{feff}# Leading comment

            font_family JetBrains Mono
            include other.conf
            color255 #123456
            foreground #f8f8f2
            background #282a36
            cursor none
            cursor_text_color background
            selection_foreground NONE
            selection_background #44475a
            active_border_color #bd93f9
            tab_bar_background #21222c
            color1 #ff5555
            color1 #ff6e6e
        "};

        let theme = parse_kitty_theme(input).expect("valid kitty theme");
        let defaults = kitty_default_palette();

        assert_eq!(theme.foreground, RgbColor::new(0xf8, 0xf8, 0xf2));
        assert_eq!(theme.background, RgbColor::new(0x28, 0x2a, 0x36));
        assert_eq!(theme.cursor, None);
        assert_eq!(theme.cursor_text_color, Some(CursorTextColor::Background));
        assert_eq!(theme.selection_foreground, None);
        assert_eq!(
            theme.selection_background,
            Some(RgbColor::new(0x44, 0x47, 0x5a))
        );
        assert_eq!(
            theme.chrome_accents.active_border_color,
            Some(RgbColor::new(0xbd, 0x93, 0xf9))
        );
        assert_eq!(
            theme.chrome_accents.tab_bar_background,
            Some(RgbColor::new(0x21, 0x22, 0x2c))
        );
        assert_eq!(theme.ansi_color(1), Some(RgbColor::new(0xff, 0x6e, 0x6e)));
        // Unspecified slots stay overlaid on Kitty's built-in defaults.
        assert_eq!(theme.ansi_color(0), defaults.ansi_color(0));
        assert_eq!(theme.ansi_color(15), defaults.ansi_color(15));
        assert_eq!(theme.ansi_color(16), None);
    }

    #[test]
    fn parser_reports_line_numbered_errors_on_malformed_recognized_keys() {
        let missing_value = "# header\nforeground\n";
        let missing_err = parse_kitty_theme(missing_value).expect_err("missing value");
        assert!(missing_err.to_string().contains("Line 2"));
        assert!(missing_err.to_string().contains("foreground"));

        let bad_hex = "foreground #ffffff\nbackground not-a-color\n";
        let hex_err = parse_kitty_theme(bad_hex).expect_err("invalid hex");
        assert!(hex_err.to_string().contains("Line 2"));
        assert!(hex_err.to_string().contains("background"));

        let trailing = "color4 #0d73cc #ffffff\n";
        let trailing_err = parse_kitty_theme(trailing).expect_err("trailing tokens");
        assert!(trailing_err.to_string().contains("Line 1"));
        assert!(trailing_err.to_string().contains("color4"));
    }

    #[test]
    fn window_mode_resolution_respects_auto_luminance_and_explicit_overrides() {
        let dark = parse_kitty_theme("background #1e1e2e\n").expect("dark theme");
        let light = parse_kitty_theme("background #eff1f5\n").expect("light theme");

        assert_eq!(dark.natural_window_mode(), ResolvedWindowMode::Dark);
        assert_eq!(
            dark.resolve_window_mode(WindowMode::Auto),
            ResolvedWindowMode::Dark
        );
        assert_eq!(
            dark.resolve_window_mode(WindowMode::Light),
            ResolvedWindowMode::Light
        );

        assert_eq!(light.natural_window_mode(), ResolvedWindowMode::Light);
        assert_eq!(
            light.resolve_window_mode(WindowMode::Auto),
            ResolvedWindowMode::Light
        );
        assert_eq!(
            light.resolve_window_mode(WindowMode::Dark),
            ResolvedWindowMode::Dark
        );
    }

    #[test]
    fn kitty_themes_dir_prefers_kitty_config_directory_then_xdg_then_home() {
        use std::ffi::OsStr;
        use std::path::Path;

        let home = Path::new("/home/tester");

        assert_eq!(
            kitty_themes_dir_from(
                Some(OsStr::new("/custom/kitty")),
                Some(OsStr::new("/custom/xdg")),
                Some(home)
            ),
            Some(PathBuf::from("/custom/kitty/themes"))
        );

        #[cfg(unix)]
        assert_eq!(
            kitty_themes_dir_from(
                Some(OsStr::new("relative/kitty")),
                Some(OsStr::new("/custom/xdg")),
                Some(home)
            ),
            Some(PathBuf::from("/custom/xdg/kitty/themes"))
        );

        assert_eq!(
            kitty_themes_dir_from(None, None, Some(home)),
            Some(PathBuf::from("/home/tester/.config/kitty/themes"))
        );
        assert_eq!(kitty_themes_dir_from(None, None, None), None);
    }

    #[test]
    fn load_and_list_themes_enforce_four_tier_precedence_and_error_rules() {
        let temp_dir = TempDir::new().expect("temp dir");
        let snaptty_themes = temp_dir.path().join("snaptty_themes");
        let kitty_themes = temp_dir.path().join("kitty_themes");
        fs::create_dir_all(&snaptty_themes).expect("create snaptty themes");
        fs::create_dir_all(&kitty_themes).expect("create kitty themes");

        let direct_path = temp_dir.path().join("custom-direct.conf");
        fs::write(&direct_path, "background #102030\n").expect("write direct theme");

        // Shared name present in both snaptty and kitty dirs; snaptty wins.
        fs::write(
            snaptty_themes.join("shared.conf"),
            "background #111111\nforeground #eeeeee\n",
        )
        .expect("write snaptty shared");
        fs::write(
            kitty_themes.join("shared.conf"),
            "background #999999\nforeground #000000\n",
        )
        .expect("write kitty shared");
        fs::write(kitty_themes.join("kitty-only.conf"), "background #222222\n")
            .expect("write kitty-only");
        // Non-.conf files should be ignored when listing.
        fs::write(snaptty_themes.join("README.md"), "not a theme").expect("write readme");

        let search_dirs = ThemeSearchDirs {
            snaptty_themes_dir: Some(snaptty_themes.clone()),
            kitty_themes_dir: Some(kitty_themes.clone()),
        };

        let direct = load_theme_from(&direct_path.display().to_string(), &search_dirs)
            .expect("direct file loads");
        assert_eq!(direct.name, "custom-direct");
        assert_eq!(direct.source, ThemeSource::DirectFile(direct_path));
        assert_eq!(direct.palette.background, RgbColor::new(0x10, 0x20, 0x30));

        let shared = load_theme_from("shared", &search_dirs).expect("shared resolves");
        assert_eq!(
            shared.source,
            ThemeSource::SnapttyDir(snaptty_themes.join("shared.conf"))
        );
        assert_eq!(shared.palette.background, RgbColor::new(0x11, 0x11, 0x11));

        let kitty_only = load_theme_from("kitty-only", &search_dirs).expect("kitty-only resolves");
        assert_eq!(
            kitty_only.source,
            ThemeSource::KittyDir(kitty_themes.join("kitty-only.conf"))
        );

        let bundled = load_theme_from("default-dark", &search_dirs).expect("bundled resolves");
        assert_eq!(bundled.source, ThemeSource::Bundled);

        // Missing explicit .conf path must fail instead of falling back to bundled themes.
        let missing_conf_err = load_theme_from("default-dark.conf", &search_dirs)
            .expect_err("missing explicit .conf path");
        assert!(missing_conf_err.to_string().contains("was not found"));

        let traversal_err = load_theme_from("..", &search_dirs).expect_err("path traversal");
        assert!(traversal_err.to_string().contains("Invalid theme name"));

        let unknown_err = load_theme_from("missing-theme", &search_dirs).expect_err("unknown");
        assert!(unknown_err.to_string().contains("--list-themes"));

        let listed = list_themes_from(&search_dirs);
        let names: Vec<&str> = listed.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["default-dark", "default-light", "kitty-only", "shared"]
        );
        assert_eq!(listed[0].source, ThemeSource::Bundled);
        assert_eq!(
            listed[2].source,
            ThemeSource::KittyDir(kitty_themes.join("kitty-only.conf"))
        );
        assert_eq!(
            listed[3].source,
            ThemeSource::SnapttyDir(snaptty_themes.join("shared.conf"))
        );

        let formatted = format_theme_list(&listed);
        let expected_prefix = indoc! {"
            default-dark   bundled
            default-light  bundled
        "};
        assert!(formatted.starts_with(expected_prefix), "{formatted}");
        assert!(formatted.contains("kitty ("), "{formatted}");
        assert!(formatted.contains("snaptty ("), "{formatted}");
    }
}
