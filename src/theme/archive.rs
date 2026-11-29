use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io::{Read, Seek};
use std::path::Path;

use anyhow::Context as _;
use serde::Deserialize;
use zip::ZipArchive;

use super::parser::parse_kitty_theme;
use super::types::{ResolvedWindowMode, RgbColor, ThemeMetadata, ThemePreviewColors};

const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;
const MAX_THEME_CONF_BYTES: usize = 256 * 1024;

/// Controls whether indexing a `kitty-themes.zip` archive computes theme mode and color swatches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveIndexDetail {
    /// Only extract names, stems, and archive paths without decompressing `.conf` files.
    LookupOnly,
    /// Populate `mode` and `preview` swatches (reading `.conf` files when `themes.json` omits colors).
    WithPreviews,
}

/// Metadata extracted from `##` comment headers inside a Kitty `.conf` theme file.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct KittyHeaderMetadata {
    /// Display name declared via `## name:`.
    pub name: Option<String>,
    /// Author declared via `## author:`.
    pub author: Option<String>,
    /// License declared via `## license:`.
    pub license: Option<String>,
    /// Upstream URL declared via `## upstream:`.
    pub upstream: Option<String>,
}

/// Theme catalog entry resolved from a `kitty-themes.zip` archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KittyArchiveEntry {
    /// Theme display name used for lookup and `--list-themes`.
    pub name: String,
    /// Filename stem of the `.conf` entry (for example `tokyo_night_night`).
    pub file_stem: String,
    /// Normalized path of the `.conf` file inside the ZIP archive.
    pub zip_entry_path: String,
    /// Creator, license, mode, and swatch preview metadata.
    pub metadata: ThemeMetadata,
}

/// Reusable handle over an opened `kitty-themes.zip` archive for single-open index and theme reads.
pub struct OpenKittyArchive<R: Read + Seek> {
    archive: ZipArchive<R>,
}

impl<R: Read + Seek> OpenKittyArchive<R> {
    /// Opens a `kitty-themes.zip` archive from `reader`.
    ///
    /// # Errors
    ///
    /// Returns an error if `reader` does not contain a valid ZIP archive.
    pub fn open(reader: R) -> anyhow::Result<Self> {
        let archive = ZipArchive::new(reader).context("Failed to open Kitty themes ZIP archive")?;
        Ok(Self { archive })
    }

    /// Reads and indexes all theme entries inside the opened archive using `detail`.
    ///
    /// # Errors
    ///
    /// Returns an error if `themes.json` exceeds the safety cap or is malformed, or if any
    /// referenced entry path is unsafe.
    pub fn read_index(
        &mut self,
        detail: ArchiveIndexDetail,
    ) -> anyhow::Result<Vec<KittyArchiveEntry>> {
        if let Some(index_entry_path) = find_themes_json_entry(&self.archive) {
            return read_entries_from_themes_json(&mut self.archive, &index_entry_path, detail);
        }

        Ok(read_entries_from_conf_scan(&mut self.archive, detail))
    }

    /// Reads the UTF-8 `.conf` contents for `zip_entry_path` from the opened archive.
    ///
    /// # Errors
    ///
    /// Returns an error if `zip_entry_path` is unsafe, missing, exceeds the size cap, or is not
    /// valid UTF-8.
    pub fn read_theme(&mut self, zip_entry_path: &str) -> anyhow::Result<String> {
        let safe_entry_path = validate_archive_entry_path(zip_entry_path)?;
        read_zip_entry_to_string(&mut self.archive, &safe_entry_path, MAX_THEME_CONF_BYTES)
    }
}

#[derive(Debug, Deserialize)]
struct RawArchiveThemeJson {
    name: Option<String>,
    file: String,
    author: Option<String>,
    license: Option<String>,
    is_dark: Option<bool>,
    background: Option<String>,
    foreground: Option<String>,
    color1: Option<String>,
    color2: Option<String>,
    color3: Option<String>,
    color4: Option<String>,
    color5: Option<String>,
    color6: Option<String>,
}

/// Parses `## name:`, `## author:`, `## license:`, and `## upstream:` headers from a Kitty `.conf` file.
#[must_use]
pub fn parse_kitty_header_metadata(contents: &str) -> KittyHeaderMetadata {
    let mut metadata = KittyHeaderMetadata::default();
    let stripped = contents.strip_prefix('\u{feff}').unwrap_or(contents);

    for raw_line in stripped.lines() {
        let trimmed = raw_line.trim();
        let Some(rest) = trimmed.strip_prefix("##") else {
            continue;
        };

        let Some((raw_key, raw_value)) = rest.split_once(':') else {
            continue;
        };

        let key = raw_key.trim();
        let value = normalize_optional_text(raw_value);
        match key {
            "name" if metadata.name.is_none() => metadata.name = value,
            "author" if metadata.author.is_none() => metadata.author = value,
            "license" if metadata.license.is_none() => metadata.license = value,
            "upstream" if metadata.upstream.is_none() => metadata.upstream = value,
            _ => {}
        }
    }

    metadata
}

/// Reads and indexes all theme entries inside a `kitty-themes.zip` archive with full previews.
///
/// Prefers `themes.json` (either at archive root or beneath a top-level wrapper directory) and
/// falls back to scanning `themes/*.conf` entries when `themes.json` is absent.
///
/// # Errors
///
/// Returns an error if the ZIP archive is invalid, `themes.json` exceeds the safety limit or is
/// malformed, or any referenced archive path is unsafe.
pub fn read_kitty_archive_index<R: Read + Seek>(
    reader: R,
) -> anyhow::Result<Vec<KittyArchiveEntry>> {
    read_kitty_archive_index_with_detail(reader, ArchiveIndexDetail::WithPreviews)
}

/// Reads and indexes theme entries inside a `kitty-themes.zip` archive using `detail`.
///
/// # Errors
///
/// Returns an error if the ZIP archive is invalid, `themes.json` exceeds the safety limit or is
/// malformed, or any referenced archive path is unsafe.
pub fn read_kitty_archive_index_with_detail<R: Read + Seek>(
    reader: R,
    detail: ArchiveIndexDetail,
) -> anyhow::Result<Vec<KittyArchiveEntry>> {
    let mut open_archive = OpenKittyArchive::open(reader)?;
    open_archive.read_index(detail)
}

/// Reads the UTF-8 `.conf` contents for `zip_entry_path` from a `kitty-themes.zip` archive.
///
/// # Errors
///
/// Returns an error if `zip_entry_path` is unsafe, missing from the archive, exceeds the size cap,
/// or is not valid UTF-8.
pub fn read_kitty_archive_theme<R: Read + Seek>(
    reader: R,
    zip_entry_path: &str,
) -> anyhow::Result<String> {
    let mut open_archive = OpenKittyArchive::open(reader)?;
    open_archive.read_theme(zip_entry_path)
}

fn find_themes_json_entry<R: Read + Seek>(archive: &ZipArchive<R>) -> Option<String> {
    let mut candidates: Vec<String> = archive
        .file_names()
        .flatten()
        .filter(|name| is_themes_json_path(name))
        .map(std::borrow::Cow::into_owned)
        .collect();

    candidates.sort_by(|left, right| {
        let left_depth = left.matches('/').count();
        let right_depth = right.matches('/').count();
        left_depth
            .cmp(&right_depth)
            .then_with(|| left.len().cmp(&right.len()))
            .then_with(|| left.cmp(right))
    });
    candidates.into_iter().next()
}

fn is_themes_json_path(entry_name: &str) -> bool {
    if entry_name == "themes.json" {
        return true;
    }

    let Some((prefix, file_name)) = entry_name.split_once('/') else {
        return false;
    };

    !prefix.is_empty() && file_name == "themes.json" && is_safe_relative_path(entry_name)
}

fn read_entries_from_themes_json<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index_entry_path: &str,
    detail: ArchiveIndexDetail,
) -> anyhow::Result<Vec<KittyArchiveEntry>> {
    let json_text = read_zip_entry_to_string(archive, index_entry_path, MAX_INDEX_BYTES)?;
    let clean_json = json_text.strip_prefix('\u{feff}').unwrap_or(&json_text);
    let raw_entries: Vec<RawArchiveThemeJson> = serde_json::from_str(clean_json)
        .with_context(|| format!("Failed to parse `{index_entry_path}` in Kitty themes archive"))?;

    let prefix = index_entry_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let known_entries: BTreeSet<String> = archive
        .file_names()
        .flatten()
        .map(std::borrow::Cow::into_owned)
        .collect();

    let mut entries = Vec::with_capacity(raw_entries.len());
    for raw in raw_entries {
        let resolved_path = resolve_archive_relative_path(prefix, &raw.file)?;
        if !known_entries.contains(&resolved_path) {
            continue;
        }

        let Some(file_stem) = conf_file_stem(&resolved_path) else {
            continue;
        };

        let display_name = raw
            .name
            .as_deref()
            .and_then(normalize_optional_text)
            .unwrap_or_else(|| file_stem.replace('_', " "));

        let mut mode = raw.is_dark.map(|is_dark| {
            if is_dark {
                ResolvedWindowMode::Dark
            } else {
                ResolvedWindowMode::Light
            }
        });
        let mut preview = preview_from_json_fields(&raw);

        if detail == ArchiveIndexDetail::WithPreviews
            && (preview.is_none() || mode.is_none())
            && let Ok(conf_contents) =
                read_zip_entry_to_string(archive, &resolved_path, MAX_THEME_CONF_BYTES)
            && let Ok(palette) = parse_kitty_theme(&conf_contents)
        {
            if mode.is_none() {
                mode = Some(palette.natural_window_mode());
            }
            if preview.is_none() {
                preview = Some(palette.preview_colors());
            }
        }

        entries.push(KittyArchiveEntry {
            name: display_name,
            file_stem,
            zip_entry_path: resolved_path,
            metadata: ThemeMetadata {
                author: raw.author.as_deref().and_then(normalize_optional_text),
                license: raw.license.as_deref().and_then(normalize_optional_text),
                mode,
                preview,
            },
        });
    }

    Ok(entries)
}

fn read_entries_from_conf_scan<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    detail: ArchiveIndexDetail,
) -> Vec<KittyArchiveEntry> {
    let mut conf_paths: Vec<String> = archive
        .file_names()
        .flatten()
        .filter(|name| is_safe_relative_path(name) && is_conf_entry(name))
        .map(std::borrow::Cow::into_owned)
        .collect();
    conf_paths.sort();

    let mut entries = Vec::with_capacity(conf_paths.len());
    for entry_path in conf_paths {
        let Some(file_stem) = conf_file_stem(&entry_path) else {
            continue;
        };

        let Ok(contents) = read_zip_entry_to_string(archive, &entry_path, MAX_THEME_CONF_BYTES)
        else {
            continue;
        };

        let header = parse_kitty_header_metadata(&contents);
        let parsed = if detail == ArchiveIndexDetail::WithPreviews {
            parse_kitty_theme(&contents).ok()
        } else {
            None
        };
        let display_name = header.name.unwrap_or_else(|| file_stem.replace('_', " "));

        entries.push(KittyArchiveEntry {
            name: display_name,
            file_stem,
            zip_entry_path: entry_path,
            metadata: ThemeMetadata {
                author: header.author,
                license: header.license,
                mode: parsed
                    .as_ref()
                    .map(super::types::ColorTheme::natural_window_mode),
                preview: parsed
                    .as_ref()
                    .map(super::types::ColorTheme::preview_colors),
            },
        });
    }

    entries
}

fn preview_from_json_fields(raw: &RawArchiveThemeJson) -> Option<ThemePreviewColors> {
    let background = RgbColor::parse_hex(raw.background.as_deref()?).ok()?;
    let foreground = RgbColor::parse_hex(raw.foreground.as_deref()?).ok()?;
    let accents = [
        RgbColor::parse_hex(raw.color1.as_deref()?).ok()?,
        RgbColor::parse_hex(raw.color2.as_deref()?).ok()?,
        RgbColor::parse_hex(raw.color3.as_deref()?).ok()?,
        RgbColor::parse_hex(raw.color4.as_deref()?).ok()?,
        RgbColor::parse_hex(raw.color5.as_deref()?).ok()?,
        RgbColor::parse_hex(raw.color6.as_deref()?).ok()?,
    ];

    Some(ThemePreviewColors {
        background,
        foreground,
        accents,
    })
}

fn read_zip_entry_to_string<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entry_path: &str,
    max_bytes: usize,
) -> anyhow::Result<String> {
    let entry = archive
        .by_name(entry_path)
        .with_context(|| format!("Archive entry `{entry_path}` was not found"))?;

    if entry.is_dir() {
        anyhow::bail!("Archive entry `{entry_path}` is a directory, not a file");
    }

    let declared_size = entry.size();
    let max_bytes_u64 = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    if declared_size > max_bytes_u64 {
        anyhow::bail!(
            "Archive entry `{entry_path}` exceeds maximum allowed size ({declared_size} > {max_bytes} bytes)"
        );
    }

    let mut buffer = Vec::new();
    let mut limited_reader = entry.take(max_bytes_u64.saturating_add(1));
    limited_reader
        .read_to_end(&mut buffer)
        .with_context(|| format!("Failed to read archive entry `{entry_path}`"))?;

    if buffer.len() > max_bytes {
        anyhow::bail!(
            "Archive entry `{entry_path}` exceeds maximum allowed size ({max_bytes} bytes)"
        );
    }

    String::from_utf8(buffer)
        .with_context(|| format!("Archive entry `{entry_path}` is not valid UTF-8"))
}

fn resolve_archive_relative_path(prefix: &str, relative: &str) -> anyhow::Result<String> {
    let clean_relative = validate_archive_entry_path(relative)?;
    if prefix.is_empty() {
        Ok(clean_relative)
    } else {
        Ok(format!("{prefix}/{clean_relative}"))
    }
}

fn validate_archive_entry_path(raw_path: &str) -> anyhow::Result<String> {
    let trimmed = raw_path.trim();
    if !is_safe_relative_path(trimmed) {
        anyhow::bail!("Unsafe archive entry path `{trimmed}`");
    }

    Ok(trimmed.to_owned())
}

fn is_safe_relative_path(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains('\0') {
        return false;
    }

    let parts: Vec<&str> = path.split('/').collect();
    !parts
        .iter()
        .any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
}

fn is_conf_entry(entry_path: &str) -> bool {
    let path = Path::new(entry_path);
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("conf"))
}

fn conf_file_stem(entry_path: &str) -> Option<String> {
    let path = Path::new(entry_path);
    let is_conf = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("conf"));
    if !is_conf {
        return None;
    }

    path.file_stem()
        .and_then(OsStr::to_str)
        .filter(|stem| !stem.is_empty())
        .map(ToOwned::to_owned)
}

fn normalize_optional_text(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
