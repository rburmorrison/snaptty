use anyhow::Context as _;

use super::builtin::kitty_default_palette;
use super::types::{ColorTheme, CursorTextColor, RgbColor};

/// Parses a Kitty `.conf` color theme, overlaying recognized directives onto Kitty's built-in
/// default dark palette.
///
/// Unknown Kitty directives are ignored so real-world Kitty theme files load cleanly.
///
/// # Errors
///
/// Returns an error with the 1-based line number and key name if a recognized color directive is
/// missing its value, has extra trailing tokens, or contains an invalid hex color.
pub fn parse_kitty_theme(contents: &str) -> anyhow::Result<ColorTheme> {
    let mut palette = kitty_default_palette();
    let stripped = contents.strip_prefix('\u{feff}').unwrap_or(contents);

    for (index, raw_line) in stripped.lines().enumerate() {
        let line_number = index + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let (key, value_rest) = split_directive(trimmed);
        apply_directive(&mut palette, key, value_rest, line_number)?;
    }

    Ok(palette)
}

fn split_directive(line: &str) -> (&str, &str) {
    line.find(char::is_whitespace)
        .map_or((line, ""), |boundary| {
            let key = &line[..boundary];
            let value = line[boundary..].trim();
            (key, value)
        })
}

fn apply_directive(
    palette: &mut ColorTheme,
    key: &str,
    value_rest: &str,
    line_number: usize,
) -> anyhow::Result<()> {
    match key {
        "foreground" => {
            palette.foreground = parse_required_hex(key, value_rest, line_number)?;
        }
        "background" => {
            palette.background = parse_required_hex(key, value_rest, line_number)?;
        }
        "cursor" => {
            palette.cursor = parse_optional_hex(key, value_rest, line_number)?;
        }
        "cursor_text_color" => {
            palette.cursor_text_color = parse_cursor_text_color(key, value_rest, line_number)?;
        }
        "selection_foreground" => {
            palette.selection_foreground = parse_optional_hex(key, value_rest, line_number)?;
        }
        "selection_background" => {
            palette.selection_background = parse_optional_hex(key, value_rest, line_number)?;
        }
        "active_border_color" => {
            palette.chrome_accents.active_border_color =
                parse_optional_hex(key, value_rest, line_number)?;
        }
        "tab_bar_background" => {
            palette.chrome_accents.tab_bar_background =
                parse_optional_hex(key, value_rest, line_number)?;
        }
        _ => {
            if let Some(ansi_index) = parse_ansi_color_key(key) {
                palette.ansi[ansi_index] = parse_required_hex(key, value_rest, line_number)?;
            }
        }
    }

    Ok(())
}

fn parse_ansi_color_key(key: &str) -> Option<usize> {
    let suffix = key.strip_prefix("color")?;
    let index: usize = suffix.parse().ok()?;
    (index < 16).then_some(index)
}

fn parse_single_token<'a>(
    key: &str,
    value_rest: &'a str,
    line_number: usize,
) -> anyhow::Result<&'a str> {
    let mut tokens = value_rest.split_whitespace();
    let Some(token) = tokens.next() else {
        anyhow::bail!("Line {line_number}: missing value for `{key}`");
    };

    if tokens.next().is_some() {
        anyhow::bail!("Line {line_number}: unexpected trailing tokens for `{key}`");
    }

    Ok(token)
}

fn parse_required_hex(key: &str, value_rest: &str, line_number: usize) -> anyhow::Result<RgbColor> {
    let token = parse_single_token(key, value_rest, line_number)?;
    RgbColor::parse_hex(token)
        .with_context(|| format!("Line {line_number}: invalid value for `{key}`"))
}

fn parse_optional_hex(
    key: &str,
    value_rest: &str,
    line_number: usize,
) -> anyhow::Result<Option<RgbColor>> {
    let token = parse_single_token(key, value_rest, line_number)?;
    if token.eq_ignore_ascii_case("none") {
        return Ok(None);
    }

    let color = RgbColor::parse_hex(token)
        .with_context(|| format!("Line {line_number}: invalid value for `{key}`"))?;
    Ok(Some(color))
}

fn parse_cursor_text_color(
    key: &str,
    value_rest: &str,
    line_number: usize,
) -> anyhow::Result<Option<CursorTextColor>> {
    let token = parse_single_token(key, value_rest, line_number)?;
    if token.eq_ignore_ascii_case("none") {
        return Ok(None);
    }

    if token.eq_ignore_ascii_case("background") {
        return Ok(Some(CursorTextColor::Background));
    }

    let color = RgbColor::parse_hex(token)
        .with_context(|| format!("Line {line_number}: invalid value for `{key}`"))?;
    Ok(Some(CursorTextColor::Color(color)))
}
