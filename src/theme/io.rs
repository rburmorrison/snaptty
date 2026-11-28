use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::Context as _;

use super::builtin::{BUNDLED_THEMES, find_bundled_theme};
use super::parser::parse_kitty_theme;
use super::types::{DiscoveredTheme, LoadedTheme, ThemeSource};

/// Filesystem directories searched when discovering Kitty `.conf` themes by name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ThemeSearchDirs {
    /// User `snaptty` themes directory (`<config_dir>/snaptty/themes`).
    pub snaptty_themes_dir: Option<PathBuf>,
    /// User Kitty themes directory (`~/.config/kitty/themes` or `$KITTY_CONFIG_DIRECTORY/themes`).
    pub kitty_themes_dir: Option<PathBuf>,
}

/// Resolves the platform default `snaptty` and Kitty theme discovery directories.
#[must_use]
pub fn default_theme_search_dirs() -> ThemeSearchDirs {
    let snaptty_themes_dir = crate::config::default_config_dir().map(|dir| dir.join("themes"));

    let kitty_config_dir = std::env::var_os("KITTY_CONFIG_DIRECTORY");
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME");
    let home_dir = directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_path_buf());
    let kitty_themes_dir = kitty_themes_dir_from(
        kitty_config_dir.as_deref(),
        xdg_config_home.as_deref(),
        home_dir.as_deref(),
    );

    ThemeSearchDirs {
        snaptty_themes_dir,
        kitty_themes_dir,
    }
}

/// Resolves the Kitty `themes` directory from environment overrides and the user's home directory.
#[must_use]
pub fn kitty_themes_dir_from(
    kitty_config_dir_env: Option<&OsStr>,
    xdg_config_home: Option<&OsStr>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(raw_kitty) = kitty_config_dir_env
        && !raw_kitty.is_empty()
    {
        let kitty_path = Path::new(raw_kitty);
        if kitty_path.is_absolute() {
            return Some(kitty_path.join("themes"));
        }
    }

    #[cfg(unix)]
    if let Some(raw_xdg) = xdg_config_home
        && !raw_xdg.is_empty()
    {
        let xdg_path = Path::new(raw_xdg);
        if xdg_path.is_absolute() {
            return Some(xdg_path.join("kitty").join("themes"));
        }
    }

    #[cfg(not(unix))]
    let _ = xdg_config_home;

    home_dir.map(|home| home.join(".config").join("kitty").join("themes"))
}

/// Loads a Kitty color theme by path or name using the platform theme search directories.
///
/// # Errors
///
/// Returns an error if `spec` is empty, points to a missing or unreadable theme file, matches no
/// known theme, or contains invalid Kitty color syntax.
pub fn load_theme(spec: &str) -> anyhow::Result<LoadedTheme> {
    load_theme_from(spec, &default_theme_search_dirs())
}

/// Loads a Kitty color theme by path or name using explicit `search_dirs`.
///
/// Discovery order:
/// 1. Direct file path (`spec`)
/// 2. `<snaptty_themes_dir>/<name>.conf`
/// 3. `<kitty_themes_dir>/<name>.conf`
/// 4. Bundled themes
///
/// # Errors
///
/// Returns an error if `spec` is empty, looks like a file path that does not exist, fails to read
/// or parse, matches no theme across all tiers, or uses an invalid theme name.
pub fn load_theme_from(spec: &str, search_dirs: &ThemeSearchDirs) -> anyhow::Result<LoadedTheme> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Theme name or path cannot be empty");
    }

    let candidate_path = Path::new(trimmed);
    if candidate_path.is_file() {
        return read_theme_file(
            direct_file_theme_name(candidate_path, trimmed),
            candidate_path,
            ThemeSource::DirectFile(candidate_path.to_path_buf()),
        );
    }

    if looks_like_theme_path(trimmed) {
        anyhow::bail!("Theme file `{trimmed}` was not found");
    }

    validate_theme_name(trimmed)?;

    if let Some(snaptty_dir) = &search_dirs.snaptty_themes_dir {
        let snaptty_file = snaptty_dir.join(format!("{trimmed}.conf"));
        if snaptty_file.is_file() {
            return read_theme_file(
                trimmed.to_owned(),
                &snaptty_file,
                ThemeSource::SnapttyDir(snaptty_file.clone()),
            );
        }
    }

    if let Some(kitty_dir) = &search_dirs.kitty_themes_dir {
        let kitty_file = kitty_dir.join(format!("{trimmed}.conf"));
        if kitty_file.is_file() {
            return read_theme_file(
                trimmed.to_owned(),
                &kitty_file,
                ThemeSource::KittyDir(kitty_file.clone()),
            );
        }
    }

    if let Some(bundled) = find_bundled_theme(trimmed) {
        let palette = parse_kitty_theme(bundled.contents)
            .with_context(|| format!("Failed to parse bundled theme `{}`", bundled.name))?;
        return Ok(LoadedTheme {
            name: bundled.name.to_owned(),
            source: ThemeSource::Bundled,
            palette,
        });
    }

    anyhow::bail!(
        "Unknown theme `{trimmed}`. Run `snaptty --list-themes` to see available themes or pass a path to a Kitty `.conf` file"
    )
}

/// Lists all available bundled and user-discovered Kitty themes using default search directories.
#[must_use]
pub fn list_themes() -> Vec<DiscoveredTheme> {
    list_themes_from(&default_theme_search_dirs())
}

/// Lists all available bundled and discovered themes across `search_dirs`, deduplicated by name
/// according to discovery precedence (`SnapttyDir` > `KittyDir` > `Bundled`) and sorted by name.
#[must_use]
pub fn list_themes_from(search_dirs: &ThemeSearchDirs) -> Vec<DiscoveredTheme> {
    let mut by_name: BTreeMap<String, ThemeSource> = BTreeMap::new();

    for bundled in BUNDLED_THEMES {
        by_name.insert(bundled.name.to_owned(), ThemeSource::Bundled);
    }

    if let Some(kitty_dir) = &search_dirs.kitty_themes_dir {
        collect_directory_themes(kitty_dir, ThemeSource::KittyDir, &mut by_name);
    }

    if let Some(snaptty_dir) = &search_dirs.snaptty_themes_dir {
        collect_directory_themes(snaptty_dir, ThemeSource::SnapttyDir, &mut by_name);
    }

    by_name
        .into_iter()
        .map(|(name, source)| DiscoveredTheme { name, source })
        .collect()
}

fn read_theme_file(name: String, path: &Path, source: ThemeSource) -> anyhow::Result<LoadedTheme> {
    let contents = fs::read_to_string(path)
        .with_context(|| format!("Failed to read theme file `{}`", path.display()))?;
    let palette = parse_kitty_theme(&contents)
        .with_context(|| format!("Invalid Kitty theme in `{}`", path.display()))?;

    Ok(LoadedTheme {
        name,
        source,
        palette,
    })
}

fn direct_file_theme_name(path: &Path, fallback: &str) -> String {
    path.file_stem()
        .and_then(OsStr::to_str)
        .filter(|stem| !stem.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn looks_like_theme_path(spec: &str) -> bool {
    spec.contains('/')
        || spec.contains('\\')
        || Path::new(spec)
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("conf"))
}

fn validate_theme_name(name: &str) -> anyhow::Result<()> {
    let mut components = Path::new(name).components();
    let is_single_normal = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && name != "."
        && name != "..";

    if is_single_normal {
        Ok(())
    } else {
        anyhow::bail!("Invalid theme name `{name}`")
    }
}

fn collect_directory_themes(
    directory: &Path,
    make_source: fn(PathBuf) -> ThemeSource,
    by_name: &mut BTreeMap<String, ThemeSource>,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };

    for entry_result in entries {
        let Ok(entry) = entry_result else {
            continue;
        };

        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        let is_conf = path
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|extension| extension.eq_ignore_ascii_case("conf"));
        if !is_conf {
            continue;
        }

        let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
            continue;
        };
        if stem.is_empty() {
            continue;
        }

        by_name.insert(stem.to_owned(), make_source(path));
    }
}
