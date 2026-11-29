use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::{Cursor, Read, Seek, Write};
use std::path::Path;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};
use snaptty::theme::{
    ResolvedWindowMode, ThemePreviewColors, parse_kitty_header_metadata, parse_kitty_theme,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::license::{ApprovedLicense, LicenseDecision, classify_license};

const MAX_ARCHIVE_ENTRY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Deserialize)]
struct UpstreamThemeJson {
    name: Option<String>,
    file: String,
    author: Option<String>,
    license: Option<String>,
    upstream: Option<String>,
    blurb: Option<String>,
    is_dark: Option<bool>,
}

#[derive(Debug, Serialize)]
struct BundledThemeJson {
    name: String,
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    license: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    upstream: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    blurb: Option<String>,
    is_dark: bool,
    background: String,
    foreground: String,
    color1: String,
    color2: String,
    color3: String,
    color4: String,
    color5: String,
    color6: String,
}

/// Verified theme entry selected for inclusion in `resources/themes/kitty-themes.zip`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncludedTheme {
    /// Theme display name.
    pub name: String,
    /// Relative `.conf` path inside the generated archive (for example `themes/Tokyo_Night.conf`).
    pub archive_file: String,
    /// Attributed author or maintainer, if declared.
    pub author: Option<String>,
    /// Canonical approved license.
    pub license: ApprovedLicense,
    /// Upstream URL, if declared.
    pub upstream: Option<String>,
    /// Optional theme description.
    pub blurb: Option<String>,
    /// Whether the theme is naturally dark.
    pub is_dark: bool,
    /// Verbatim `.conf` bytes copied from upstream.
    pub conf_bytes: Vec<u8>,
    /// Compact preview palette parsed via `snaptty::theme::parse_kitty_theme`.
    pub preview: ThemePreviewColors,
}

/// Theme excluded because `snaptty::theme::parse_kitty_theme` rejected its `.conf` syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedParserEntry {
    /// Theme display name.
    pub name: String,
    /// Relative upstream `.conf` path.
    pub file: String,
    /// Parser error message.
    pub error: String,
}

/// Complete audit output of filtering an upstream `kitty-themes` archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    /// Total theme entries listed in upstream `themes.json`.
    pub total_upstream: usize,
    /// Verified themes sorted deterministically by archive file path.
    pub included: Vec<IncludedTheme>,
    /// Themes excluded by license policy, grouped by raw license label.
    pub skipped_by_license: BTreeMap<String, Vec<String>>,
    /// Themes that passed license checks but failed `snaptty`'s parser.
    pub skipped_by_parser: Vec<SkippedParserEntry>,
    /// Deterministic ZIP archive bytes ready to write to `resources/themes/kitty-themes.zip`.
    pub output_zip_bytes: Vec<u8>,
}

enum ProcessedEntry {
    Included(IncludedTheme),
    SkippedLicense { name: String, reason: String },
    SkippedParser(SkippedParserEntry),
}

/// Filters an upstream `kovidgoyal/kitty-themes` ZIP archive and builds a deterministic bundled ZIP.
///
/// # Errors
///
/// Returns an error if the upstream archive cannot be opened, lacks `themes.json`, contains unsafe
/// or non-`.conf` paths, has duplicate archive paths, or cannot be serialized into the output ZIP.
pub fn sync_kitty_themes_archive<R: Read + Seek>(reader: R) -> anyhow::Result<SyncReport> {
    let mut upstream = ZipArchive::new(reader).context("Failed to open upstream ZIP archive")?;
    let index_entry_path = find_themes_json_entry(&upstream)
        .context("Upstream archive does not contain `themes.json`")?;

    let prefix = index_entry_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let raw_json_bytes = read_entry_bytes(&mut upstream, &index_entry_path)?;
    let raw_json_text = std::str::from_utf8(&raw_json_bytes)
        .with_context(|| format!("Upstream `{index_entry_path}` is not valid UTF-8"))?;
    let clean_json = raw_json_text
        .strip_prefix('\u{feff}')
        .unwrap_or(raw_json_text);
    let raw_entries: Vec<UpstreamThemeJson> = serde_json::from_str(clean_json)
        .with_context(|| format!("Failed to parse `{index_entry_path}`"))?;

    let total_upstream = raw_entries.len();
    let mut included = Vec::new();
    let mut skipped_by_license: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut skipped_by_parser = Vec::new();

    for raw in &raw_entries {
        match process_upstream_entry(&mut upstream, prefix, raw)? {
            ProcessedEntry::Included(entry) => included.push(entry),
            ProcessedEntry::SkippedLicense { name, reason } => {
                skipped_by_license.entry(reason).or_default().push(name);
            }
            ProcessedEntry::SkippedParser(skipped) => skipped_by_parser.push(skipped),
        }
    }

    included.sort_by(|left, right| {
        left.archive_file
            .cmp(&right.archive_file)
            .then_with(|| left.name.cmp(&right.name))
    });
    dedup_archive_paths(&included)?;

    let output_zip_bytes = build_deterministic_zip(&included)?;

    Ok(SyncReport {
        total_upstream,
        included,
        skipped_by_license,
        skipped_by_parser,
        output_zip_bytes,
    })
}

fn process_upstream_entry<R: Read + Seek>(
    upstream: &mut ZipArchive<R>,
    prefix: &str,
    raw: &UpstreamThemeJson,
) -> anyhow::Result<ProcessedEntry> {
    let relative_file = normalize_relative_conf_path(&raw.file)?;
    let upstream_entry_path = if prefix.is_empty() {
        relative_file.clone()
    } else {
        format!("{prefix}/{relative_file}")
    };

    let conf_bytes = read_entry_bytes(upstream, &upstream_entry_path)
        .with_context(|| format!("Failed to read upstream theme file `{upstream_entry_path}`"))?;
    let conf_text = std::str::from_utf8(&conf_bytes)
        .with_context(|| format!("Upstream theme `{upstream_entry_path}` is not valid UTF-8"))?;
    let header = parse_kitty_header_metadata(conf_text);

    let fallback_stem = Path::new(&relative_file)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or(&relative_file);
    let name = clean_optional_str(raw.name.as_deref())
        .or(header.name)
        .unwrap_or_else(|| fallback_stem.replace('_', " "));

    let approved_license =
        match verify_theme_license(raw.license.as_deref(), header.license.as_deref(), conf_text) {
            LicenseDecision::Approved(license) => license,
            LicenseDecision::Rejected(reason) => {
                return Ok(ProcessedEntry::SkippedLicense { name, reason });
            }
        };

    let palette = match parse_kitty_theme(conf_text) {
        Ok(palette) => palette,
        Err(error) => {
            return Ok(ProcessedEntry::SkippedParser(SkippedParserEntry {
                name,
                file: relative_file,
                error: error.to_string(),
            }));
        }
    };

    let is_dark = raw
        .is_dark
        .unwrap_or_else(|| palette.natural_window_mode() == ResolvedWindowMode::Dark);
    let preview = palette.preview_colors();

    Ok(ProcessedEntry::Included(IncludedTheme {
        name,
        archive_file: relative_file,
        author: clean_optional_str(raw.author.as_deref()).or(header.author),
        license: approved_license,
        upstream: clean_optional_str(raw.upstream.as_deref()).or(header.upstream),
        blurb: clean_optional_str(raw.blurb.as_deref()),
        is_dark,
        conf_bytes,
        preview,
    }))
}

fn verify_theme_license(
    json_license: Option<&str>,
    header_license: Option<&str>,
    conf_text: &str,
) -> LicenseDecision {
    let clean_json = clean_optional_str(json_license);
    let clean_header = clean_optional_str(header_license);

    let approved = match (clean_json.as_deref(), clean_header.as_deref()) {
        (Some(json_raw), Some(header_raw)) => {
            match (
                classify_license(Some(json_raw)),
                classify_license(Some(header_raw)),
            ) {
                (LicenseDecision::Approved(json_lic), LicenseDecision::Approved(header_lic))
                    if json_lic == header_lic =>
                {
                    json_lic
                }
                (LicenseDecision::Approved(json_lic), LicenseDecision::Approved(header_lic)) => {
                    return LicenseDecision::Rejected(format!(
                        "license mismatch: themes.json={}, header={}",
                        json_lic.spdx_id(),
                        header_lic.spdx_id()
                    ));
                }
                (LicenseDecision::Rejected(reason), _) | (_, LicenseDecision::Rejected(reason)) => {
                    return LicenseDecision::Rejected(reason);
                }
            }
        }
        (Some(single), None) | (None, Some(single)) => match classify_license(Some(single)) {
            LicenseDecision::Approved(license) => license,
            LicenseDecision::Rejected(reason) => return LicenseDecision::Rejected(reason),
        },
        (None, None) => return classify_license(None),
    };

    if approved == ApprovedLicense::Mpl2
        && conf_text
            .to_ascii_lowercase()
            .contains("incompatible with secondary licenses")
    {
        return LicenseDecision::Rejected(String::from(
            "MPL-2.0 (Incompatible With Secondary Licenses)",
        ));
    }

    LicenseDecision::Approved(approved)
}

fn dedup_archive_paths(included: &[IncludedTheme]) -> anyhow::Result<()> {
    let mut seen = BTreeSet::new();
    for entry in included {
        if !seen.insert(entry.archive_file.as_str()) {
            anyhow::bail!("Duplicate archive path `{}`", entry.archive_file);
        }
    }
    Ok(())
}

fn build_deterministic_zip(included: &[IncludedTheme]) -> anyhow::Result<Vec<u8>> {
    let index_entries: Vec<BundledThemeJson> = included
        .iter()
        .map(|entry| BundledThemeJson {
            name: entry.name.clone(),
            file: entry.archive_file.clone(),
            author: entry.author.clone(),
            license: entry.license.spdx_id(),
            upstream: entry.upstream.clone(),
            blurb: entry.blurb.clone(),
            is_dark: entry.is_dark,
            background: entry.preview.background.to_hex(),
            foreground: entry.preview.foreground.to_hex(),
            color1: entry.preview.accents[0].to_hex(),
            color2: entry.preview.accents[1].to_hex(),
            color3: entry.preview.accents[2].to_hex(),
            color4: entry.preview.accents[3].to_hex(),
            color5: entry.preview.accents[4].to_hex(),
            color6: entry.preview.accents[5].to_hex(),
        })
        .collect();
    let index_json = serde_json::to_vec_pretty(&index_entries)
        .context("Failed to serialize bundled `themes.json`")?;

    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644);

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);

        writer
            .start_file("themes.json", options)
            .context("Failed to start `themes.json` in output ZIP")?;
        writer
            .write_all(&index_json)
            .context("Failed to write `themes.json` to output ZIP")?;

        for entry in included {
            writer
                .start_file(&entry.archive_file, options)
                .with_context(|| {
                    format!("Failed to start `{}` in output ZIP", entry.archive_file)
                })?;
            writer.write_all(&entry.conf_bytes).with_context(|| {
                format!("Failed to write `{}` to output ZIP", entry.archive_file)
            })?;
        }

        writer.finish().context("Failed to finalize output ZIP")?;
    }

    Ok(cursor.into_inner())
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

fn read_entry_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    entry_path: &str,
) -> anyhow::Result<Vec<u8>> {
    let entry = archive
        .by_name(entry_path)
        .with_context(|| format!("Missing archive entry `{entry_path}`"))?;
    let max_u64 = u64::try_from(MAX_ARCHIVE_ENTRY_BYTES).unwrap_or(u64::MAX);
    if entry.size() > max_u64 {
        anyhow::bail!("Archive entry `{entry_path}` exceeds {MAX_ARCHIVE_ENTRY_BYTES} bytes");
    }

    let mut bytes = Vec::new();
    entry
        .take(max_u64.saturating_add(1))
        .read_to_end(&mut bytes)
        .with_context(|| format!("Failed reading `{entry_path}`"))?;
    if bytes.len() > MAX_ARCHIVE_ENTRY_BYTES {
        anyhow::bail!("Archive entry `{entry_path}` exceeds {MAX_ARCHIVE_ENTRY_BYTES} bytes");
    }

    Ok(bytes)
}

fn normalize_relative_conf_path(raw: &str) -> anyhow::Result<String> {
    let trimmed = raw.trim();
    if !is_safe_relative_path(trimmed) {
        anyhow::bail!("Unsafe relative path `{trimmed}` in upstream archive");
    }

    let is_conf = Path::new(trimmed)
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("conf"));
    if !is_conf {
        anyhow::bail!("Expected `.conf` theme file path, got `{trimmed}`");
    }

    Ok(trimmed.to_owned())
}

fn is_safe_relative_path(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains('\0') {
        return false;
    }

    !path
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
}

fn clean_optional_str(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}
