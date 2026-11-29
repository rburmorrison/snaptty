use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};

use anyhow::Context as _;

use super::archive::{
    ArchiveIndexDetail, KittyArchiveEntry, OpenKittyArchive, parse_kitty_header_metadata,
    read_kitty_archive_index_with_detail,
};
use super::builtin::{
    BUNDLED_THEMES, builtin_theme_metadata, list_bundled_kitty_themes, open_bundled_kitty_archive,
};
use super::matching::{MatchCandidate, normalize_theme_key, resolve_candidate_match};
use super::parser::parse_kitty_theme;
use super::types::{ColorTheme, DiscoveredTheme, LoadedTheme, ThemeMetadata, ThemeSource};

/// Filesystem locations searched when discovering Kitty `.conf` themes by name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ThemeSearchDirs {
    /// User `snaptty` themes directory (`<config_dir>/snaptty/themes`).
    pub snaptty_themes_dir: Option<PathBuf>,
    /// User Kitty themes directory (`~/.config/kitty/themes` or `$KITTY_CONFIG_DIRECTORY/themes`).
    pub kitty_themes_dir: Option<PathBuf>,
    /// Local Kitty theme cache archive (`kitty-themes.zip`).
    pub kitty_cache_archive: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirectoryScanMode {
    LookupOnly,
    WithMetadata,
}

struct DirectoryThemeEntry {
    name: String,
    file_stem: String,
    path: PathBuf,
    metadata: ThemeMetadata,
}

struct ConfFilePath {
    path: PathBuf,
    file_stem: String,
}

/// Resolves the platform default `snaptty` and Kitty theme discovery locations.
#[must_use]
pub fn default_theme_search_dirs() -> ThemeSearchDirs {
    let snaptty_themes_dir = crate::config::default_config_dir().map(|dir| dir.join("themes"));

    let kitty_config_dir = std::env::var_os("KITTY_CONFIG_DIRECTORY");
    let kitty_cache_dir = std::env::var_os("KITTY_CACHE_DIRECTORY");
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME");
    let xdg_cache_home = std::env::var_os("XDG_CACHE_HOME");
    let base_dirs = directories::BaseDirs::new();
    let home_dir = base_dirs.as_ref().map(|dirs| dirs.home_dir().to_path_buf());
    let platform_cache_dir = base_dirs
        .as_ref()
        .map(|dirs| dirs.cache_dir().to_path_buf());

    let kitty_themes_dir = kitty_themes_dir_from(
        kitty_config_dir.as_deref(),
        xdg_config_home.as_deref(),
        home_dir.as_deref(),
    );
    let kitty_cache_archive = kitty_cache_archive_from(
        kitty_cache_dir.as_deref(),
        xdg_cache_home.as_deref(),
        platform_cache_dir.as_deref(),
        home_dir.as_deref(),
    );

    ThemeSearchDirs {
        snaptty_themes_dir,
        kitty_themes_dir,
        kitty_cache_archive,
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

/// Resolves Kitty's `kitty-themes.zip` cache path from environment overrides and platform defaults.
#[must_use]
pub fn kitty_cache_archive_from(
    kitty_cache_dir_env: Option<&OsStr>,
    xdg_cache_home: Option<&OsStr>,
    platform_cache_dir: Option<&Path>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(raw_kitty_cache) = kitty_cache_dir_env
        && !raw_kitty_cache.is_empty()
    {
        let cache_path = Path::new(raw_kitty_cache);
        if cache_path.is_absolute() {
            return Some(cache_path.join("kitty-themes.zip"));
        }
    }

    // Kitty ignores XDG_CACHE_HOME on macOS and always writes to ~/Library/Caches/kitty.
    #[cfg(target_os = "macos")]
    {
        let _ = xdg_cache_home;
        let cache_root = platform_cache_dir
            .map(Path::to_path_buf)
            .or_else(|| home_dir.map(|home| home.join("Library").join("Caches")));
        cache_root.map(|root| root.join("kitty").join("kitty-themes.zip"))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = platform_cache_dir;
        if let Some(raw_xdg) = xdg_cache_home
            && !raw_xdg.is_empty()
        {
            let xdg_path = Path::new(raw_xdg);
            if xdg_path.is_absolute() {
                return Some(xdg_path.join("kitty").join("kitty-themes.zip"));
            }
        }

        home_dir.map(|home| home.join(".cache").join("kitty").join("kitty-themes.zip"))
    }

    #[cfg(windows)]
    {
        let _ = (xdg_cache_home, home_dir);
        platform_cache_dir.map(|root| root.join("kitty").join("kitty-themes.zip"))
    }
}

/// Loads a Kitty color theme by path or name using the platform theme search directories.
///
/// # Errors
///
/// Returns an error if `spec` is empty, points to a missing or unreadable theme file, matches no
/// known theme, is ambiguous, or contains invalid Kitty color syntax.
pub fn load_theme(spec: &str) -> anyhow::Result<LoadedTheme> {
    load_theme_from(spec, &default_theme_search_dirs())
}

/// Loads a Kitty color theme by path or name using explicit `search_dirs`.
///
/// Discovery order:
/// 1. Direct file path (`spec`)
/// 2. `<snaptty_themes_dir>/*.conf`
/// 3. `<kitty_themes_dir>/*.conf`
/// 4. Kitty local cache (`kitty-themes.zip`)
/// 5. Built-in `snaptty` themes (`default-dark`, `default-light`)
/// 6. Bundled Kitty themes (`resources/themes/kitty-themes.zip`)
///
/// # Errors
///
/// Returns an error if `spec` is empty, looks like a file path that does not exist, fails to read
/// or parse, matches multiple themes ambiguously, matches no theme across all tiers, or uses an
/// invalid theme name.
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

    if let Some(snaptty_dir) = &search_dirs.snaptty_themes_dir
        && let Some(loaded) =
            load_from_directory_tier(trimmed, snaptty_dir, ThemeSource::SnapttyDir)?
    {
        return Ok(loaded);
    }

    if let Some(kitty_dir) = &search_dirs.kitty_themes_dir
        && let Some(loaded) = load_from_directory_tier(trimmed, kitty_dir, ThemeSource::KittyDir)?
    {
        return Ok(loaded);
    }

    if let Some(cache_archive) = &search_dirs.kitty_cache_archive
        && let Some(loaded) = load_from_kitty_cache(trimmed, cache_archive)?
    {
        return Ok(loaded);
    }

    if let Some(loaded) = load_from_builtin_tier(trimmed)? {
        return Ok(loaded);
    }

    if let Some(loaded) = load_from_bundled_kitty_tier(trimmed)? {
        return Ok(loaded);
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

/// Lists all available themes across `search_dirs`, deduplicated case-insensitively by precedence
/// (`SnapttyDir` > `KittyDir` > `KittyCache` > `Bundled` > `BundledKitty`) and sorted by name.
#[must_use]
pub fn list_themes_from(search_dirs: &ThemeSearchDirs) -> Vec<DiscoveredTheme> {
    let mut by_key: BTreeMap<String, DiscoveredTheme> = BTreeMap::new();

    // Collect highest-to-lowest precedence so first-wins tie-breaking within each tier matches
    // `load_theme_from`.
    if let Some(snaptty_dir) = &search_dirs.snaptty_themes_dir {
        for entry in collect_directory_entries(snaptty_dir, DirectoryScanMode::WithMetadata) {
            insert_first_discovered(
                &mut by_key,
                DiscoveredTheme {
                    name: entry.name,
                    source: ThemeSource::SnapttyDir(entry.path),
                    metadata: entry.metadata,
                },
            );
        }
    }

    if let Some(kitty_dir) = &search_dirs.kitty_themes_dir {
        for entry in collect_directory_entries(kitty_dir, DirectoryScanMode::WithMetadata) {
            insert_first_discovered(
                &mut by_key,
                DiscoveredTheme {
                    name: entry.name,
                    source: ThemeSource::KittyDir(entry.path),
                    metadata: entry.metadata,
                },
            );
        }
    }

    if let Some(cache_archive) = &search_dirs.kitty_cache_archive
        && let Some(cached_entries) = read_kitty_cache_index(cache_archive)
    {
        for entry in cached_entries {
            insert_first_discovered(
                &mut by_key,
                DiscoveredTheme {
                    name: entry.name,
                    source: ThemeSource::KittyCache(cache_archive.clone()),
                    metadata: entry.metadata,
                },
            );
        }
    }

    for bundled in &BUNDLED_THEMES {
        insert_first_discovered(
            &mut by_key,
            DiscoveredTheme {
                name: bundled.name.to_owned(),
                source: ThemeSource::Bundled,
                metadata: builtin_theme_metadata(bundled),
            },
        );
    }

    if let Ok(bundled_kitty) = list_bundled_kitty_themes() {
        for entry in bundled_kitty {
            insert_first_discovered(
                &mut by_key,
                DiscoveredTheme {
                    name: entry.name,
                    source: ThemeSource::BundledKitty,
                    metadata: entry.metadata,
                },
            );
        }
    }

    let mut themes: Vec<DiscoveredTheme> = by_key.into_values().collect();
    themes.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.name.cmp(&right.name))
    });
    themes
}

fn insert_first_discovered(by_key: &mut BTreeMap<String, DiscoveredTheme>, theme: DiscoveredTheme) {
    let key = normalize_theme_key(&theme.name);
    if !key.is_empty() {
        by_key.entry(key).or_insert(theme);
    }
}

fn load_from_directory_tier(
    query: &str,
    directory: &Path,
    make_source: fn(PathBuf) -> ThemeSource,
) -> anyhow::Result<Option<LoadedTheme>> {
    let entries = collect_directory_entries(directory, DirectoryScanMode::LookupOnly);
    if entries.is_empty() {
        return Ok(None);
    }

    let candidates: Vec<MatchCandidate<'_, &DirectoryThemeEntry>> = entries
        .iter()
        .map(|entry| MatchCandidate {
            display_name: &entry.name,
            file_stem: Some(&entry.file_stem),
            value: entry,
        })
        .collect();

    let Some(matched) = resolve_candidate_match(query, &candidates)? else {
        return Ok(None);
    };

    read_theme_file(
        matched.name.clone(),
        &matched.path,
        make_source(matched.path.clone()),
    )
    .map(Some)
}

fn load_from_kitty_cache(query: &str, archive_path: &Path) -> anyhow::Result<Option<LoadedTheme>> {
    if !archive_path.is_file() {
        return Ok(None);
    }

    let Ok(file) = File::open(archive_path) else {
        return Ok(None);
    };
    let Ok(mut open_archive) = OpenKittyArchive::open(file) else {
        return Ok(None);
    };
    let Ok(entries) = open_archive.read_index(ArchiveIndexDetail::LookupOnly) else {
        return Ok(None);
    };

    load_matched_entry_from_archive(
        query,
        &entries,
        &mut open_archive,
        ThemeSource::KittyCache(archive_path.to_path_buf()),
        &archive_path.display().to_string(),
    )
}

fn load_from_builtin_tier(query: &str) -> anyhow::Result<Option<LoadedTheme>> {
    let candidates: Vec<MatchCandidate<'_, &super::builtin::BundledTheme>> = BUNDLED_THEMES
        .iter()
        .map(|theme| MatchCandidate {
            display_name: theme.name,
            file_stem: Some(theme.name),
            value: theme,
        })
        .collect();

    let Some(matched) = resolve_candidate_match(query, &candidates)? else {
        return Ok(None);
    };

    let palette = parse_kitty_theme(matched.contents)
        .with_context(|| format!("Failed to parse bundled theme `{}`", matched.name))?;

    Ok(Some(LoadedTheme {
        name: matched.name.to_owned(),
        source: ThemeSource::Bundled,
        palette,
    }))
}

fn load_from_bundled_kitty_tier(query: &str) -> anyhow::Result<Option<LoadedTheme>> {
    let mut open_archive = open_bundled_kitty_archive()?;
    let entries = open_archive.read_index(ArchiveIndexDetail::LookupOnly)?;

    load_matched_entry_from_archive(
        query,
        &entries,
        &mut open_archive,
        ThemeSource::BundledKitty,
        "bundled Kitty themes archive",
    )
}

fn load_matched_entry_from_archive<R: Read + Seek>(
    query: &str,
    entries: &[KittyArchiveEntry],
    open_archive: &mut OpenKittyArchive<R>,
    source: ThemeSource,
    archive_label: &str,
) -> anyhow::Result<Option<LoadedTheme>> {
    let candidates: Vec<MatchCandidate<'_, &KittyArchiveEntry>> = entries
        .iter()
        .map(|entry| MatchCandidate {
            display_name: &entry.name,
            file_stem: Some(&entry.file_stem),
            value: entry,
        })
        .collect();

    let Some(matched) = resolve_candidate_match(query, &candidates)? else {
        return Ok(None);
    };

    let contents = open_archive
        .read_theme(&matched.zip_entry_path)
        .with_context(|| {
            format!(
                "Failed to read theme `{}` from `{archive_label}`",
                matched.name
            )
        })?;
    let palette = parse_kitty_theme(&contents).with_context(|| {
        format!(
            "Invalid Kitty theme `{}` in `{archive_label}`",
            matched.name
        )
    })?;

    Ok(Some(LoadedTheme {
        name: matched.name.clone(),
        source,
        palette,
    }))
}

fn read_kitty_cache_index(archive_path: &Path) -> Option<Vec<KittyArchiveEntry>> {
    if !archive_path.is_file() {
        return None;
    }

    let file = File::open(archive_path).ok()?;
    read_kitty_archive_index_with_detail(file, ArchiveIndexDetail::WithPreviews).ok()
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

fn collect_directory_entries(
    directory: &Path,
    mode: DirectoryScanMode,
) -> Vec<DirectoryThemeEntry> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };

    let mut conf_paths: Vec<ConfFilePath> = Vec::new();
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

        let Some(file_stem) = path
            .file_stem()
            .and_then(OsStr::to_str)
            .filter(|stem| !stem.is_empty())
            .map(ToOwned::to_owned)
        else {
            continue;
        };

        conf_paths.push(ConfFilePath { path, file_stem });
    }

    // Sort paths deterministically before reading so first-wins matching is stable.
    conf_paths.sort_by(|left, right| left.path.cmp(&right.path));

    conf_paths
        .into_iter()
        .map(|entry| read_directory_entry(entry.path, entry.file_stem, mode))
        .collect()
}

fn read_directory_entry(
    path: PathBuf,
    file_stem: String,
    mode: DirectoryScanMode,
) -> DirectoryThemeEntry {
    let Ok(contents) = fs::read_to_string(&path) else {
        return DirectoryThemeEntry {
            name: file_stem.clone(),
            file_stem,
            path,
            metadata: ThemeMetadata::default(),
        };
    };

    let header = parse_kitty_header_metadata(&contents);
    let parsed = if mode == DirectoryScanMode::WithMetadata {
        parse_kitty_theme(&contents).ok()
    } else {
        None
    };
    let display_name = header.name.unwrap_or_else(|| file_stem.clone());

    let metadata = ThemeMetadata {
        author: header.author,
        license: header.license,
        mode: parsed.as_ref().map(ColorTheme::natural_window_mode),
        preview: parsed.as_ref().map(ColorTheme::preview_colors),
    };

    DirectoryThemeEntry {
        name: display_name,
        file_stem,
        path,
        metadata,
    }
}
