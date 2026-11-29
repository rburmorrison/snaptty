//! Kitty color theme parsing, discovery, and luminance resolution.

mod archive;
mod builtin;
mod io;
mod listing;
mod matching;
mod parser;
mod types;

pub use archive::{
    ArchiveIndexDetail, KittyArchiveEntry, KittyHeaderMetadata, parse_kitty_header_metadata,
    read_kitty_archive_index, read_kitty_archive_index_with_detail, read_kitty_archive_theme,
};
pub use builtin::{
    BUNDLED_THEMES, BundledTheme, find_bundled_theme, kitty_default_palette,
    list_bundled_kitty_themes,
};
pub use io::{
    ThemeSearchDirs, default_theme_search_dirs, kitty_cache_archive_from, kitty_themes_dir_from,
    list_themes, list_themes_from, load_theme, load_theme_from,
};
pub use listing::{
    ThemeListStyle, format_theme_list, format_theme_list_with_style, ordered_themes_for_listing,
};
pub use matching::{normalize_theme_key, slugify_theme_name};
pub use parser::parse_kitty_theme;
pub use types::{
    ChromeAccentHints, ColorTheme, CursorTextColor, DiscoveredTheme, LIGHT_LUMINANCE_THRESHOLD,
    LoadedTheme, ResolvedWindowMode, RgbColor, ThemeMetadata, ThemePreviewColors, ThemeSource,
};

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

        #[cfg(windows)]
        let (home, custom_kitty) = (Path::new(r"C:\home\tester"), r"C:\custom\kitty");
        #[cfg(not(windows))]
        let (home, custom_kitty) = (Path::new("/home/tester"), "/custom/kitty");

        assert_eq!(
            kitty_themes_dir_from(
                Some(OsStr::new(custom_kitty)),
                Some(OsStr::new("/custom/xdg")),
                Some(home)
            ),
            Some(PathBuf::from(custom_kitty).join("themes"))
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
            Some(home.join(".config").join("kitty").join("themes"))
        );
        assert_eq!(kitty_themes_dir_from(None, None, None), None);
    }

    #[test]
    fn load_and_list_themes_enforce_precedence_and_error_rules() {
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
            kitty_cache_archive: None,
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
        assert!(names.contains(&"default-dark"));
        assert!(names.contains(&"default-light"));
        assert!(names.contains(&"kitty-only"));
        assert!(names.contains(&"shared"));

        let default_dark_entry = listed
            .iter()
            .find(|entry| entry.name == "default-dark")
            .expect("default-dark listed");
        assert_eq!(default_dark_entry.source, ThemeSource::Bundled);

        let kitty_only_entry = listed
            .iter()
            .find(|entry| entry.name == "kitty-only")
            .expect("kitty-only listed");
        assert_eq!(
            kitty_only_entry.source,
            ThemeSource::KittyDir(kitty_themes.join("kitty-only.conf"))
        );

        let shared_entry = listed
            .iter()
            .find(|entry| entry.name == "shared")
            .expect("shared listed");
        assert_eq!(
            shared_entry.source,
            ThemeSource::SnapttyDir(snaptty_themes.join("shared.conf"))
        );

        let plain = format_theme_list(&listed);
        assert!(plain.contains("Built-in Themes"), "{plain}");
        assert!(plain.contains("User Themes"), "{plain}");
        assert!(plain.contains("Kitty User Themes"), "{plain}");
        assert!(!plain.contains("\x1b["), "{plain}");

        let ansi = format_theme_list_with_style(&listed, ThemeListStyle::AnsiColor);
        assert!(ansi.contains("\x1b[1;36mBuilt-in Themes"), "{ansi}");
        assert!(ansi.contains("\x1b[38;2;"), "{ansi}");
        assert!(ansi.contains(" Aa "), "{ansi}");
    }

    #[test]
    fn kitty_cache_archive_from_respects_env_and_platform_conventions() {
        use std::ffi::OsStr;
        use std::path::Path;

        #[cfg(windows)]
        let (home, platform_cache, custom_kitty_cache) = (
            Path::new(r"C:\home\tester"),
            Path::new(r"C:\Users\tester\AppData\Local"),
            r"C:\custom\kitty-cache",
        );
        #[cfg(not(windows))]
        let (home, platform_cache, custom_kitty_cache) = (
            Path::new("/home/tester"),
            Path::new("/Users/tester/Library/Caches"),
            "/custom/kitty-cache",
        );

        assert_eq!(
            kitty_cache_archive_from(
                Some(OsStr::new(custom_kitty_cache)),
                Some(OsStr::new("/custom/xdg-cache")),
                Some(platform_cache),
                Some(home)
            ),
            Some(PathBuf::from(custom_kitty_cache).join("kitty-themes.zip"))
        );

        #[cfg(target_os = "macos")]
        assert_eq!(
            kitty_cache_archive_from(
                Some(OsStr::new("relative/cache")),
                Some(OsStr::new("/custom/xdg-cache")),
                Some(platform_cache),
                Some(home)
            ),
            Some(PathBuf::from(
                "/Users/tester/Library/Caches/kitty/kitty-themes.zip"
            ))
        );

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            assert_eq!(
                kitty_cache_archive_from(
                    None,
                    Some(OsStr::new("/custom/xdg-cache")),
                    Some(platform_cache),
                    Some(home)
                ),
                Some(PathBuf::from("/custom/xdg-cache/kitty/kitty-themes.zip"))
            );
            assert_eq!(
                kitty_cache_archive_from(None, None, None, Some(home)),
                Some(PathBuf::from("/home/tester/.cache/kitty/kitty-themes.zip"))
            );
        }

        #[cfg(windows)]
        assert_eq!(
            kitty_cache_archive_from(
                Some(OsStr::new(r"relative\cache")),
                None,
                Some(platform_cache),
                Some(home)
            ),
            Some(platform_cache.join("kitty").join("kitty-themes.zip"))
        );

        assert_eq!(kitty_cache_archive_from(None, None, None, None), None);
    }

    #[test]
    fn archive_reader_and_cache_precedence_handle_matching_corruption_and_safety() {
        use std::io::Write as _;

        let temp_dir = TempDir::new().expect("temp dir");
        let cache_zip = temp_dir.path().join("kitty-themes.zip");
        let kitty_dir = temp_dir.path().join("kitty_themes");
        fs::create_dir_all(&kitty_dir).expect("create kitty dir");

        {
            let file = fs::File::create(&cache_zip).expect("create cache zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();

            writer
                .start_file("kitty-themes-master/themes.json", options)
                .expect("start themes.json");
            writer
                .write_all(
                    br#"[
                        {"name": "Tokyo Night", "file": "themes/tokyo_night_night.conf", "author": "Folke", "license": "MIT", "is_dark": true},
                        {"name": "Cache Only", "file": "themes/cache_only.conf", "author": "Kitty Author", "license": "GPL-3.0", "is_dark": false}
                    ]"#,
                )
                .expect("write themes.json");

            writer
                .start_file("kitty-themes-master/themes/tokyo_night_night.conf", options)
                .expect("start tokyo");
            writer
                .write_all(b"foreground #c0caf5\nbackground #1a1b26\n")
                .expect("write tokyo");

            writer
                .start_file("kitty-themes-master/themes/cache_only.conf", options)
                .expect("start cache only");
            writer
                .write_all(b"foreground #111111\nbackground #f5f5f5\n")
                .expect("write cache only");

            writer.finish().expect("finish zip");
        }

        // Override Tokyo Night in KittyDir to verify KittyDir > KittyCache.
        fs::write(
            kitty_dir.join("tokyo.conf"),
            "## name: Tokyo Night\nforeground #ffffff\nbackground #101010\n",
        )
        .expect("write kitty override");

        let search_dirs = ThemeSearchDirs {
            snaptty_themes_dir: None,
            kitty_themes_dir: Some(kitty_dir),
            kitty_cache_archive: Some(cache_zip.clone()),
        };

        let overridden = load_theme_from("tokyo night", &search_dirs).expect("overridden loads");
        assert!(matches!(overridden.source, ThemeSource::KittyDir(_)));
        assert_eq!(
            overridden.palette.background,
            RgbColor::new(0x10, 0x10, 0x10)
        );

        let cached_by_name = load_theme_from("cache only", &search_dirs).expect("cache by name");
        assert_eq!(cached_by_name.source, ThemeSource::KittyCache(cache_zip));
        assert_eq!(cached_by_name.name, "Cache Only");

        let cached_by_slug = load_theme_from("cache-only", &search_dirs).expect("cache by slug");
        assert_eq!(cached_by_slug.name, "Cache Only");

        let cached_by_stem = load_theme_from("cache_only", &search_dirs).expect("cache by stem");
        assert_eq!(cached_by_stem.name, "Cache Only");

        let listed = list_themes_from(&search_dirs);
        let cache_only_listed = listed
            .iter()
            .find(|entry| entry.name == "Cache Only")
            .expect("cache only listed");
        assert_eq!(
            cache_only_listed.metadata.author.as_deref(),
            Some("Kitty Author")
        );
        assert_eq!(
            cache_only_listed.metadata.license.as_deref(),
            Some("GPL-3.0")
        );
        assert_eq!(
            cache_only_listed.metadata.mode,
            Some(ResolvedWindowMode::Light)
        );
        assert!(cache_only_listed.metadata.preview.is_some());
    }

    #[test]
    fn matching_resolves_slugs_and_reports_ambiguity() {
        let candidates = [
            matching::MatchCandidate {
                display_name: "Solarized Dark",
                file_stem: Some("solarized_dark"),
                value: 1,
            },
            matching::MatchCandidate {
                display_name: "Solarized: Dark",
                file_stem: Some("solarized_dark_alt"),
                value: 2,
            },
        ];
        let exact = matching::resolve_candidate_match("solarized dark", &candidates);
        assert_eq!(exact.expect("exact match wins"), Some(&1));
        let unique_slug = matching::resolve_candidate_match("solarized-dark-alt", &candidates);
        assert_eq!(unique_slug.expect("unique stem"), Some(&2));
        let ambiguous_collision = matching::resolve_candidate_match("solarized-dark", &candidates)
            .expect_err("ambiguous slug should error");
        assert!(ambiguous_collision.to_string().contains("ambiguous"));

        // Case-insensitive duplicate display names are deduplicated instead of raising ambiguity.
        let dup_candidates = [
            matching::MatchCandidate {
                display_name: "Rose Pine",
                file_stem: Some("rose_pine"),
                value: 10,
            },
            matching::MatchCandidate {
                display_name: "rose pine",
                file_stem: Some("rose_pine_alt"),
                value: 20,
            },
        ];
        let deduped = matching::resolve_candidate_match("rose-pine", &dup_candidates);
        assert_eq!(deduped.expect("deduplicated match"), Some(&10));

        assert_eq!(slugify_theme_name("  Rosé_Pine++ "), "rosé-pine");
        assert_eq!(slugify_theme_name("---...---"), "");
    }

    #[test]
    fn archive_reader_handles_corrupt_cache_and_rejects_path_traversal() {
        use std::io::Write as _;

        let temp_dir = TempDir::new().expect("temp dir");
        let cache_zip = temp_dir.path().join("kitty-themes.zip");
        fs::write(&cache_zip, b"corrupt zip bytes").expect("corrupt cache");

        let search_dirs = ThemeSearchDirs {
            snaptty_themes_dir: None,
            kitty_themes_dir: None,
            kitty_cache_archive: Some(cache_zip),
        };
        let fallback_builtin =
            load_theme_from("default-dark", &search_dirs).expect("fallback to builtin");
        assert_eq!(fallback_builtin.source, ThemeSource::Bundled);

        let evil_zip = temp_dir.path().join("evil.zip");
        {
            let file = fs::File::create(&evil_zip).expect("create evil zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("themes.json", options)
                .expect("start themes.json");
            writer
                .write_all(br#"[{"name": "Evil", "file": "../evil.conf"}]"#)
                .expect("write evil json");
            writer.finish().expect("finish evil zip");
        }
        let evil_err = read_kitty_archive_index(fs::File::open(&evil_zip).expect("open evil"))
            .expect_err("reject traversal");
        assert!(evil_err.to_string().contains("Unsafe archive entry path"));
    }

    #[test]
    fn all_bundled_kitty_themes_parse_cleanly_with_licenses() {
        let mut archive =
            builtin::open_bundled_kitty_archive().expect("embedded kitty-themes.zip opens");
        let entries = archive
            .read_index(ArchiveIndexDetail::WithPreviews)
            .expect("embedded kitty-themes.zip index readable");
        assert_ne!(entries, []);
        for entry in entries {
            let contents = archive
                .read_theme(&entry.zip_entry_path)
                .expect("bundled theme file readable");
            parse_kitty_theme(&contents).unwrap_or_else(|error| {
                panic!("bundled theme `{}` failed to parse: {error}", entry.name)
            });
            assert!(
                entry
                    .metadata
                    .license
                    .as_deref()
                    .is_some_and(|license| !license.is_empty()),
                "bundled theme `{}` missing license metadata",
                entry.name
            );
            assert!(
                entry.metadata.preview.is_some(),
                "bundled theme `{}` missing preview colors",
                entry.name
            );
        }
    }

    #[test]
    fn archive_reader_handles_bom_lookup_only_and_conf_scan_fallback() {
        use std::io::{Cursor, Write as _};

        // Test BOM + hex preview fast-path + LookupOnly skipping missing/corrupt .conf read.
        let mut zip_bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut zip_bytes));
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("themes.json", options)
                .expect("start themes.json");
            writer
                .write_all(
                    "\u{feff}[{\"name\":\"Fast\",\"file\":\"themes/fast.conf\",\"is_dark\":true,\"background\":\"#111111\",\"foreground\":\"#eeeeee\",\"color1\":\"#aa0000\",\"color2\":\"#00aa00\",\"color3\":\"#aaaa00\",\"color4\":\"#0000aa\",\"color5\":\"#aa00aa\",\"color6\":\"#00aaaa\"},{\"name\":\"MissingFile\",\"file\":\"themes/missing.conf\"}]"
                        .as_bytes(),
                )
                .expect("write json");
            writer
                .start_file("themes/fast.conf", options)
                .expect("start fast");
            writer
                .write_all(b"background #111111\nforeground #eeeeee\n")
                .expect("write fast");
            writer.finish().expect("finish");
        }

        let lookup = read_kitty_archive_index_with_detail(
            Cursor::new(&zip_bytes),
            ArchiveIndexDetail::LookupOnly,
        )
        .expect("lookup index");
        assert_eq!(lookup.len(), 1);
        assert_eq!(lookup[0].name, "Fast");
        assert!(lookup[0].metadata.preview.is_some());

        // Test fallback .conf scan without themes.json and invalid UTF-8 / directory rejection.
        let mut fallback_bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut fallback_bytes));
            let options = zip::write::SimpleFileOptions::default();
            writer.add_directory("themes/", options).expect("dir");
            writer
                .start_file("themes/my_theme.conf", options)
                .expect("start conf");
            writer
                .write_all(
                    "\u{feff}## name: Header Name\n## author: Ada\n## license: MIT\nbackground #ffffff\n"
                        .as_bytes(),
                )
                .expect("write conf");
            writer
                .start_file("themes/bad_utf8.conf", options)
                .expect("start bad utf8");
            writer.write_all(&[0xff, 0xfe]).expect("write bad utf8");
            writer.finish().expect("finish");
        }

        let scanned =
            read_kitty_archive_index(Cursor::new(&fallback_bytes)).expect("scan fallback");
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].name, "Header Name");
        assert_eq!(scanned[0].metadata.author.as_deref(), Some("Ada"));
        assert_eq!(scanned[0].metadata.license.as_deref(), Some("MIT"));
        assert_eq!(scanned[0].metadata.mode, Some(ResolvedWindowMode::Light));

        assert!(read_kitty_archive_theme(Cursor::new(&fallback_bytes), "themes/").is_err());
        assert!(
            read_kitty_archive_theme(Cursor::new(&fallback_bytes), "themes/bad_utf8.conf").is_err()
        );

        let header = parse_kitty_header_metadata(
            "\u{feff}## name: First\n## name: Second\n## malformed_no_colon\n## author:  Alice \n",
        );
        assert_eq!(header.name.as_deref(), Some("First"));
        assert_eq!(header.author.as_deref(), Some("Alice"));
    }

    #[test]
    fn listing_sanitizes_control_and_bidi_chars_and_handles_edge_cases() {
        assert_eq!(format_theme_list(&[]), "");

        let themes = vec![
            DiscoveredTheme {
                name: String::from("Evil\x1b[31mName\nLine\u{202E}Two"),
                source: ThemeSource::DirectFile(PathBuf::from("/tmp/evil\x1b.conf")),
                metadata: ThemeMetadata {
                    author: Some(String::from(
                        "Ada\tLovelace\x1b[2J and a very long attribution",
                    )),
                    license: Some(String::from("MIT\x07")),
                    mode: None,
                    preview: None,
                },
            },
            DiscoveredTheme {
                name: String::from("Minimal"),
                source: ThemeSource::Bundled,
                metadata: ThemeMetadata {
                    author: Some(String::from("日本語ユーザー長すぎる名前テスト")),
                    license: None,
                    mode: Some(ResolvedWindowMode::Dark),
                    preview: None,
                },
            },
        ];

        let plain = format_theme_list_with_style(&themes, ThemeListStyle::Plain);
        assert!(!plain.contains('\x1b'), "{plain}");
        assert!(!plain.contains('\u{202E}'), "{plain}");
        assert!(!plain.contains('\x07'), "{plain}");
        assert!(plain.contains("Evil[31mName LineTwo"), "{plain}");
        assert!(plain.contains("(/tmp/evil.conf)"), "{plain}");
        assert!(plain.contains('…'), "{plain}");

        let ansi = format_theme_list_with_style(&themes, ThemeListStyle::AnsiColor);
        assert!(!ansi.contains("\x1b[31m"), "{ansi}");
        assert!(!ansi.contains("\x1b[2J"), "{ansi}");
        assert!(!ansi.contains('\u{202E}'), "{ansi}");
        assert!(ansi.contains("(/tmp/evil.conf)"), "{ansi}");
        assert!(ansi.contains("           "), "{ansi}");
    }

    #[test]
    fn load_and_list_enforce_six_tier_precedence_and_first_wins_consistency() {
        use std::io::Write as _;

        let temp_dir = TempDir::new().expect("temp dir");
        let kitty_dir = temp_dir.path().join("kitty_dir");
        let cache_zip = temp_dir.path().join("kitty-themes.zip");
        fs::create_dir_all(&kitty_dir).expect("create kitty dir");

        // Same-tier duplicate display name: alphabetically first file (`a_first.conf`) must win
        // in both load_theme_from and list_themes_from.
        fs::write(
            kitty_dir.join("a_first.conf"),
            "## name: DupName\n## author: First\nbackground #112233\n",
        )
        .expect("write first");
        fs::write(
            kitty_dir.join("b_second.conf"),
            "## name: DupName\n## author: Second\nbackground #445566\n",
        )
        .expect("write second");

        {
            let file = fs::File::create(&cache_zip).expect("create cache zip");
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("themes.json", options)
                .expect("start themes.json");
            writer
                .write_all(
                    br#"[
                        {"name": "default-dark", "file": "themes/override_builtin.conf", "author": "Cache"},
                        {"name": "Tokyo Night", "file": "themes/tokyo_cached.conf", "author": "Cached"}
                    ]"#,
                )
                .expect("write json");
            writer
                .start_file("themes/override_builtin.conf", options)
                .expect("start override");
            writer
                .write_all(b"background #010203\n")
                .expect("write override");
            writer
                .start_file("themes/tokyo_cached.conf", options)
                .expect("start tokyo");
            writer
                .write_all(b"background #040506\n")
                .expect("write tokyo");
            writer.finish().expect("finish");
        }

        let with_cache = ThemeSearchDirs {
            snaptty_themes_dir: None,
            kitty_themes_dir: Some(kitty_dir),
            kitty_cache_archive: Some(cache_zip),
        };

        let dup_loaded = load_theme_from("dupname", &with_cache).expect("dup loads");
        assert_eq!(
            dup_loaded.palette.background,
            RgbColor::new(0x11, 0x22, 0x33)
        );
        let listed_with_cache = list_themes_from(&with_cache);
        let dup_listed = listed_with_cache
            .iter()
            .find(|entry| entry.name == "DupName")
            .expect("dup listed");
        assert_eq!(dup_listed.metadata.author.as_deref(), Some("First"));

        // KittyCache > Bundled and KittyCache > BundledKitty.
        let cached_builtin = load_theme_from("default-dark", &with_cache).expect("cached wins");
        assert!(matches!(cached_builtin.source, ThemeSource::KittyCache(_)));
        assert_eq!(
            cached_builtin.palette.background,
            RgbColor::new(0x01, 0x02, 0x03)
        );
        let cached_tokyo = load_theme_from("tokyo-night", &with_cache).expect("cached tokyo");
        assert!(matches!(cached_tokyo.source, ThemeSource::KittyCache(_)));

        // Without cache, Bundled > BundledKitty and BundledKitty loads Tokyo Night.
        let without_cache = ThemeSearchDirs::default();
        let builtin_dark = load_theme_from("default-dark", &without_cache).expect("builtin wins");
        assert_eq!(builtin_dark.source, ThemeSource::Bundled);
        let bundled_tokyo = load_theme_from("tokyo-night", &without_cache).expect("bundled tokyo");
        assert_eq!(bundled_tokyo.source, ThemeSource::BundledKitty);
    }
}
