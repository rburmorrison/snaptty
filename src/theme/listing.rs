use std::fmt::Write as _;
use std::path::Path;

use unicode_width::{UnicodeWidthChar as _, UnicodeWidthStr as _};

use super::types::{DiscoveredTheme, ResolvedWindowMode, ThemePreviewColors, ThemeSource};

const MIN_NAME_COLUMN_WIDTH: usize = 4;
const MODE_COLUMN_WIDTH: usize = 5;
const MIN_AUTHOR_COLUMN_WIDTH: usize = 6;
const MAX_AUTHOR_COLUMN_WIDTH: usize = 26;
const EMPTY_SWATCH_PLACEHOLDER: &str = "           ";

/// Output styling mode for `--list-themes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeListStyle {
    /// Plain-text grouped output without ANSI escape sequences (for pipes and `NO_COLOR`).
    Plain,
    /// Terminal output with ANSI styling, dark/light badges, and 24-bit color swatches.
    AnsiColor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SectionKind {
    BuiltIn,
    SnapttyDir,
    KittyDir,
    KittyCache,
    BundledKitty,
    DirectFile,
}

struct ThemeSection<'a> {
    title: &'static str,
    subtitle: Option<String>,
    entries: Vec<&'a DiscoveredTheme>,
}

struct PreparedThemeRow {
    name: String,
    mode_text: &'static str,
    mode: Option<ResolvedWindowMode>,
    author: String,
    license: Option<String>,
    preview: Option<ThemePreviewColors>,
    direct_path: Option<String>,
}

/// Orders discovered Kitty color themes identically to [`format_theme_list_with_style`].
#[must_use]
pub fn ordered_themes_for_listing(themes: &[DiscoveredTheme]) -> Vec<&DiscoveredTheme> {
    group_sections(themes)
        .into_iter()
        .flat_map(|section| section.entries)
        .collect()
}

/// Formats discovered Kitty color themes as plain-text grouped sections for `--list-themes`.
#[must_use]
pub fn format_theme_list(themes: &[DiscoveredTheme]) -> String {
    format_theme_list_with_style(themes, ThemeListStyle::Plain)
}

/// Formats discovered Kitty color themes grouped by source using `style`.
#[must_use]
pub fn format_theme_list_with_style(themes: &[DiscoveredTheme], style: ThemeListStyle) -> String {
    if themes.is_empty() {
        return String::new();
    }

    let sections = group_sections(themes);
    let mut output = String::new();

    for (section_index, section) in sections.iter().enumerate() {
        if section_index > 0 {
            output.push('\n');
        }

        write_section_header(&mut output, section, style);
        write_section_rows(&mut output, &section.entries, style);
    }

    output
}

fn group_sections(themes: &[DiscoveredTheme]) -> Vec<ThemeSection<'_>> {
    let section_order = [
        SectionKind::BuiltIn,
        SectionKind::SnapttyDir,
        SectionKind::KittyDir,
        SectionKind::KittyCache,
        SectionKind::BundledKitty,
        SectionKind::DirectFile,
    ];

    let mut sections = Vec::new();
    for kind in section_order {
        let mut entries: Vec<&DiscoveredTheme> = themes
            .iter()
            .filter(|theme| section_kind(&theme.source) == kind)
            .collect();
        if entries.is_empty() {
            continue;
        }

        entries.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });

        sections.push(ThemeSection {
            title: section_title(kind),
            subtitle: section_subtitle(kind, &entries),
            entries,
        });
    }

    sections
}

const fn section_kind(source: &ThemeSource) -> SectionKind {
    match source {
        ThemeSource::Bundled => SectionKind::BuiltIn,
        ThemeSource::SnapttyDir(_) => SectionKind::SnapttyDir,
        ThemeSource::KittyDir(_) => SectionKind::KittyDir,
        ThemeSource::KittyCache(_) => SectionKind::KittyCache,
        ThemeSource::BundledKitty => SectionKind::BundledKitty,
        ThemeSource::DirectFile(_) => SectionKind::DirectFile,
    }
}

const fn section_title(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::BuiltIn => "Built-in Themes",
        SectionKind::SnapttyDir => "User Themes",
        SectionKind::KittyDir => "Kitty User Themes",
        SectionKind::KittyCache => "Kitty Cache Themes",
        SectionKind::BundledKitty => "Bundled Kitty Themes",
        SectionKind::DirectFile => "Theme Files",
    }
}

fn section_subtitle(kind: SectionKind, entries: &[&DiscoveredTheme]) -> Option<String> {
    let raw = match kind {
        SectionKind::BuiltIn | SectionKind::DirectFile => None,
        SectionKind::BundledKitty => Some(String::from("from kovidgoyal/kitty-themes")),
        SectionKind::SnapttyDir => entries.first().and_then(|entry| match &entry.source {
            ThemeSource::SnapttyDir(path) => path.parent().map(|dir| dir.display().to_string()),
            _ => None,
        }),
        SectionKind::KittyDir => entries.first().and_then(|entry| match &entry.source {
            ThemeSource::KittyDir(path) => path.parent().map(|dir| dir.display().to_string()),
            _ => None,
        }),
        SectionKind::KittyCache => entries.first().and_then(|entry| match &entry.source {
            ThemeSource::KittyCache(path) => Some(path.display().to_string()),
            _ => None,
        }),
    };

    raw.map(|text| sanitize_display_text(&text))
}

fn write_section_header(output: &mut String, section: &ThemeSection<'_>, style: ThemeListStyle) {
    let count = section.entries.len();
    match (style, section.subtitle.as_deref()) {
        (ThemeListStyle::AnsiColor, Some(subtitle)) => {
            let _ = writeln!(
                output,
                "\x1b[1;36m{}\x1b[0m \x1b[2m({count} · {subtitle})\x1b[0m",
                section.title
            );
        }
        (ThemeListStyle::AnsiColor, None) => {
            let _ = writeln!(
                output,
                "\x1b[1;36m{}\x1b[0m \x1b[2m({count})\x1b[0m",
                section.title
            );
        }
        (ThemeListStyle::Plain, Some(subtitle)) => {
            let _ = writeln!(output, "{} ({count}) [{subtitle}]", section.title);
        }
        (ThemeListStyle::Plain, None) => {
            let _ = writeln!(output, "{} ({count})", section.title);
        }
    }
}

fn write_section_rows(output: &mut String, entries: &[&DiscoveredTheme], style: ThemeListStyle) {
    let rows: Vec<PreparedThemeRow> = entries.iter().map(|entry| prepare_row(entry)).collect();

    let name_width = rows
        .iter()
        .map(|row| row.name.width())
        .max()
        .unwrap_or(0)
        .max(MIN_NAME_COLUMN_WIDTH);
    let author_width = rows
        .iter()
        .map(|row| row.author.width())
        .max()
        .unwrap_or(0)
        .max(MIN_AUTHOR_COLUMN_WIDTH);

    for row in &rows {
        let padded_name = pad_right(&row.name, name_width);
        let padded_mode = pad_right(row.mode_text, MODE_COLUMN_WIDTH);
        let padded_author = pad_right(&row.author, author_width);
        let license_text = row.license.as_deref().unwrap_or("—");

        match style {
            ThemeListStyle::AnsiColor => {
                let swatch = format_ansi_swatch(row.preview);
                let styled_mode = style_mode_badge(row.mode, &padded_mode);
                let styled_license = if row.license.is_some() {
                    format!("\x1b[32m{license_text}\x1b[0m")
                } else {
                    format!("\x1b[2m{license_text}\x1b[0m")
                };

                if let Some(path_note) = &row.direct_path {
                    let _ = writeln!(
                        output,
                        "  {swatch}  \x1b[1m{padded_name}\x1b[0m  {styled_mode}  \x1b[2m{padded_author}\x1b[0m  {styled_license}  \x1b[2m({path_note})\x1b[0m"
                    );
                } else {
                    let _ = writeln!(
                        output,
                        "  {swatch}  \x1b[1m{padded_name}\x1b[0m  {styled_mode}  \x1b[2m{padded_author}\x1b[0m  {styled_license}"
                    );
                }
            }
            ThemeListStyle::Plain => {
                if let Some(path_note) = &row.direct_path {
                    let _ = writeln!(
                        output,
                        "  {padded_name}  {padded_mode}  {padded_author}  {license_text}  ({path_note})"
                    );
                } else {
                    let _ = writeln!(
                        output,
                        "  {padded_name}  {padded_mode}  {padded_author}  {license_text}"
                    );
                }
            }
        }
    }
}

fn prepare_row(entry: &DiscoveredTheme) -> PreparedThemeRow {
    let name = sanitize_display_text(&entry.name);
    let mode_text = match entry.metadata.mode {
        Some(ResolvedWindowMode::Dark) => "dark",
        Some(ResolvedWindowMode::Light) => "light",
        None => "—",
    };

    let author = entry
        .metadata
        .author
        .as_deref()
        .map(sanitize_display_text)
        .filter(|clean| !clean.is_empty())
        .map_or_else(
            || String::from("—"),
            |clean| truncate_width(&clean, MAX_AUTHOR_COLUMN_WIDTH),
        );

    let license = entry
        .metadata
        .license
        .as_deref()
        .map(sanitize_display_text)
        .filter(|clean| !clean.is_empty());

    let direct_path = format_direct_path(&entry.source);

    PreparedThemeRow {
        name,
        mode_text,
        mode: entry.metadata.mode,
        author,
        license,
        preview: entry.metadata.preview,
        direct_path,
    }
}

fn format_direct_path(source: &ThemeSource) -> Option<String> {
    match source {
        ThemeSource::DirectFile(path) => {
            Some(sanitize_display_text(&display_filename_or_path(path)))
        }
        _ => None,
    }
}

fn display_filename_or_path(path: &Path) -> String {
    path.display().to_string()
}

fn style_mode_badge(mode: Option<ResolvedWindowMode>, padded: &str) -> String {
    match mode {
        Some(ResolvedWindowMode::Dark) => format!("\x1b[34m{padded}\x1b[0m"),
        Some(ResolvedWindowMode::Light) => format!("\x1b[33m{padded}\x1b[0m"),
        None => format!("\x1b[2m{padded}\x1b[0m"),
    }
}

fn format_ansi_swatch(preview: Option<ThemePreviewColors>) -> String {
    let Some(colors) = preview else {
        return String::from(EMPTY_SWATCH_PLACEHOLDER);
    };

    let mut swatch = String::with_capacity(128);
    let _ = write!(
        swatch,
        "\x1b[38;2;{};{};{};48;2;{};{};{}m Aa \x1b[0m ",
        colors.foreground.red,
        colors.foreground.green,
        colors.foreground.blue,
        colors.background.red,
        colors.background.green,
        colors.background.blue,
    );

    for accent in colors.accents {
        let _ = write!(
            swatch,
            "\x1b[38;2;{};{};{}m█",
            accent.red, accent.green, accent.blue
        );
    }
    swatch.push_str("\x1b[0m");
    swatch
}

/// Strips C0/C1 control characters and Unicode `BiDi` formatting controls from display text.
fn sanitize_display_text(raw: &str) -> String {
    let mut sanitized = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '\t' | '\n' | '\r') {
            sanitized.push(' ');
        } else if !ch.is_control() && !is_bidi_control(ch) {
            sanitized.push(ch);
        }
    }
    sanitized
}

const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn pad_right(text: &str, target_width: usize) -> String {
    let current_width = text.width();
    if current_width >= target_width {
        return text.to_owned();
    }

    let padding = target_width - current_width;
    let mut result = String::with_capacity(text.len() + padding);
    result.push_str(text);
    for _ in 0..padding {
        result.push(' ');
    }
    result
}

fn truncate_width(text: &str, max_width: usize) -> String {
    if text.width() <= max_width {
        return text.to_owned();
    }

    if max_width == 0 {
        return String::new();
    }

    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let ch_width = ch.width().unwrap_or(0);
        if used + ch_width + 1 > max_width {
            break;
        }
        out.push(ch);
        used += ch_width;
    }
    out.push('…');
    out
}
