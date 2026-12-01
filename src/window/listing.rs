use std::fmt::Write as _;

use crate::cli::{WindowMode, WindowTheme};
use crate::theme::{ColorTheme, RgbColor, kitty_default_palette};

use super::types::{
    ControlAlignment, TitleAlignment, TitlebarLayout, WindowChrome, WindowControlShape,
    WindowThemeInfo,
};
use super::{WINDOW_THEMES, resolve_window_chrome_infallible};

const FRAME_INTERIOR_WIDTH: usize = 23;
const FRAME_HORIZONTAL_RULE: &str = "───────────────────────";

/// Output styling mode for `--list-window-themes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowThemeListStyle {
    /// Plain-text output without ANSI escape sequences (for pipes and `NO_COLOR`).
    Plain,
    /// Terminal output with ANSI styling and 24-bit truecolor mini-window previews.
    AnsiColor,
}

/// Formats built-in window themes as plain text for `--list-window-themes`.
#[must_use]
pub fn format_window_theme_list() -> String {
    format_window_theme_list_with_style(WindowThemeListStyle::Plain)
}

/// Formats built-in window themes using `style`.
#[must_use]
pub fn format_window_theme_list_with_style(style: WindowThemeListStyle) -> String {
    match style {
        WindowThemeListStyle::Plain => format_plain_list(&WINDOW_THEMES),
        WindowThemeListStyle::AnsiColor => format_ansi_list(&WINDOW_THEMES),
    }
}

fn format_plain_list(themes: &[WindowThemeInfo]) -> String {
    let count = themes.len();
    let name_width = themes
        .iter()
        .map(|entry| entry.name.len())
        .max()
        .unwrap_or(0);
    let tag_width = themes
        .iter()
        .map(|entry| entry_tag(entry).unwrap_or("").len())
        .max()
        .unwrap_or(0);

    let mut output = String::new();
    let _ = writeln!(output, "Window Themes ({count}) [auto, light, dark]");

    for entry in themes {
        let tag = entry_tag(entry).unwrap_or("");
        if tag_width > 0 {
            let _ = writeln!(
                output,
                "  {:<name_width$}  {:<tag_width$}  {}",
                entry.name, tag, entry.description
            );
        } else {
            let _ = writeln!(
                output,
                "  {:<name_width$}  {}",
                entry.name, entry.description
            );
        }
    }

    output
}

fn format_ansi_list(themes: &[WindowThemeInfo]) -> String {
    let count = themes.len();
    let preview_palette = preview_dark_palette();
    let mut output = String::new();

    let _ = writeln!(
        output,
        "\x1b[1;36mWindow Themes\x1b[0m \x1b[2m({count} · modes: auto, light, dark)\x1b[0m"
    );

    for entry in themes {
        output.push('\n');
        let chrome =
            resolve_window_chrome_infallible(entry.theme, WindowMode::Dark, &preview_palette);
        write_ansi_card(&mut output, entry, &chrome, &preview_palette);
    }

    output
}

fn write_ansi_card(
    output: &mut String,
    entry: &WindowThemeInfo,
    chrome: &WindowChrome,
    preview_palette: &ColorTheme,
) {
    let border = chrome.colors.border;

    // Line 1: top border + theme name + role/status badge.
    output.push_str("  ");
    write_fg(output, border, &format!("╭{FRAME_HORIZONTAL_RULE}╮"));
    let _ = write!(output, "  \x1b[1m{}\x1b[0m", entry.name);
    if !entry.implemented {
        output.push_str("  \x1b[33mnot yet implemented\x1b[0m");
    } else if entry.theme == WindowTheme::Generic {
        output.push_str("  \x1b[32mdefault\x1b[0m");
    }
    output.push('\n');

    // Line 2: titlebar preview + description.
    output.push_str("  ");
    write_fg(output, border, "│");
    write_titlebar_interior(output, chrome);
    write_fg(output, border, "│");
    let _ = writeln!(output, "  {}", entry.description);

    // Line 3: terminal body preview + chrome layout metadata.
    output.push_str("  ");
    write_fg(output, border, "│");
    write_terminal_body_interior(output, chrome.colors.terminal_background, preview_palette);
    write_fg(output, border, "│");
    write_metadata_summary(output, chrome);
    output.push('\n');

    // Line 4: bottom border.
    output.push_str("  ");
    write_fg(output, border, &format!("╰{FRAME_HORIZONTAL_RULE}╯"));
    output.push('\n');
}

fn write_titlebar_interior(output: &mut String, chrome: &WindowChrome) {
    let titlebar_bg = chrome.colors.titlebar_background;
    let title_fg = chrome.colors.title_text;

    match chrome.theme {
        WindowTheme::Generic => {
            // 8 + 7 + 8 = 23 visible cells.
            write_fg_bg(output, title_fg, titlebar_bg, "        snaptty        ");
        }
        WindowTheme::Macos => {
            write_fg_bg(output, title_fg, titlebar_bg, " ");
            let mut dot_count = 0usize;
            for control in &chrome.controls {
                if let WindowControlShape::Circle { fill, .. } = control {
                    if dot_count > 0 {
                        write_fg_bg(output, title_fg, titlebar_bg, " ");
                    }
                    write_fg_bg(output, *fill, titlebar_bg, "●");
                    dot_count += 1;
                }
            }
            debug_assert_eq!(dot_count, 3);
            // 1 + 5 + 2 + 7 + 8 = 23 visible cells.
            write_fg_bg(output, title_fg, titlebar_bg, "  snaptty        ");
        }
        WindowTheme::Windows => {
            if let TitlebarLayout::WindowsTabStrip(spec) = &chrome.titlebar {
                // Active tab: 1 + 2 + 1 + 7 + 2 = 13 visible cells.
                write_fg_bg(output, spec.tab_text, spec.tab_background, " ");
                write_fg_bg(output, spec.badge_glyph, spec.badge_background, ">_");
                write_fg_bg(output, spec.tab_text, spec.tab_background, " snaptty ×");

                // Right tab strip: 1 + 1 + 2 + 5 + 1 = 10 visible cells.
                let caption_fg = windows_caption_glyph_color(chrome).unwrap_or(title_fg);
                write_fg_bg(output, spec.strip_accessory_color, titlebar_bg, " +");
                write_fg_bg(output, caption_fg, titlebar_bg, "  ─ □ × ");
            } else {
                write_fg_bg(output, title_fg, titlebar_bg, " snaptty               ");
            }
        }
        WindowTheme::Linux => {
            // Title: 8 + 7 + 2 = 17 visible cells.
            write_fg_bg(output, title_fg, titlebar_bg, "        ");
            write_bold_fg_bg(output, title_fg, titlebar_bg, "snaptty");
            write_fg_bg(output, title_fg, titlebar_bg, "  ");

            // Three circular headerbar pills separated by 1-cell gaps + 1 trailing cell = 6 cells.
            let mut button_index = 0usize;
            for control in &chrome.controls {
                if let WindowControlShape::CircularIconButton {
                    background,
                    glyph,
                    glyph_color,
                    ..
                } = control
                {
                    if button_index > 0 {
                        write_fg_bg(output, title_fg, titlebar_bg, " ");
                    }
                    let glyph_text = match glyph {
                        super::types::WindowControlGlyph::Minimize => "─",
                        super::types::WindowControlGlyph::Maximize => "□",
                        super::types::WindowControlGlyph::Close => "×",
                    };
                    write_fg_bg(output, *glyph_color, *background, glyph_text);
                    button_index += 1;
                }
            }
            debug_assert_eq!(button_index, 3);
            write_fg_bg(output, title_fg, titlebar_bg, " ");
        }
        WindowTheme::Teletype => {
            if let TitlebarLayout::TeletypeBezel(spec) = &chrome.titlebar {
                // 1 + 1 + 1 + 2 + 9 + 1 + 8 = 23 visible cells.
                write_fg_bg(output, title_fg, titlebar_bg, " ");
                write_fg_bg(output, spec.groove_color, titlebar_bg, "┆");
                write_fg_bg(output, spec.led_color, titlebar_bg, "●");
                write_fg_bg(output, title_fg, titlebar_bg, "  ");
                write_fg_bg(output, title_fg, spec.nameplate_fill, " snaptty ");
                write_fg_bg(output, title_fg, titlebar_bg, " ");
                write_bold_fg_bg(output, spec.brand_text_color, titlebar_bg, "SNAPTTY ");
            } else {
                write_fg_bg(output, title_fg, titlebar_bg, "        snaptty        ");
            }
        }
    }
}

fn write_terminal_body_interior(
    output: &mut String,
    terminal_bg: RgbColor,
    preview_palette: &ColorTheme,
) {
    let prompt_green = preview_palette.ansi[2];
    let text_fg = preview_palette.foreground;

    // 1 + 1 + 21 = 23 visible cells.
    write_fg_bg(output, text_fg, terminal_bg, " ");
    write_fg_bg(output, prompt_green, terminal_bg, "$");
    write_fg_bg(output, text_fg, terminal_bg, " snaptty -o out.png  ");
}

fn write_metadata_summary(output: &mut String, chrome: &WindowChrome) {
    let title_label = match (&chrome.titlebar, chrome.title_alignment) {
        (TitlebarLayout::WindowsTabStrip(_), _) => "left tab",
        (
            TitlebarLayout::Standard { .. } | TitlebarLayout::TeletypeBezel(_),
            TitleAlignment::Centered,
        ) => "centered",
        (
            TitlebarLayout::Standard { .. } | TitlebarLayout::TeletypeBezel(_),
            TitleAlignment::Left,
        ) => "left",
    };

    let controls_label = match chrome.control_alignment {
        ControlAlignment::None => "none",
        ControlAlignment::Left => "left",
        ControlAlignment::Right => "right",
    };

    let _ = write!(
        output,
        "  \x1b[2mtitle: {title_label} · controls: {controls_label} · modes:\x1b[0m \x1b[34mdark\x1b[0m \x1b[2m/\x1b[0m \x1b[33mlight\x1b[0m"
    );
}

fn windows_caption_glyph_color(chrome: &WindowChrome) -> Option<RgbColor> {
    chrome.controls.iter().find_map(|control| match control {
        WindowControlShape::FlatIconButton { glyph_color, .. } => Some(*glyph_color),
        WindowControlShape::Circle { .. } | WindowControlShape::CircularIconButton { .. } => None,
    })
}

const fn entry_tag(entry: &WindowThemeInfo) -> Option<&'static str> {
    if !entry.implemented {
        Some("not yet implemented")
    } else if matches!(entry.theme, WindowTheme::Generic) {
        Some("default")
    } else {
        None
    }
}

const fn preview_dark_palette() -> ColorTheme {
    let mut palette = kitty_default_palette();
    palette.background = RgbColor::new(0x18, 0x18, 0x1d);
    palette.foreground = RgbColor::new(0xe4, 0xe4, 0xec);
    palette.ansi[2] = RgbColor::new(0x4e, 0xc9, 0x6b);
    palette
}

fn write_fg(output: &mut String, fg: RgbColor, text: &str) {
    let _ = write!(
        output,
        "\x1b[38;2;{};{};{}m{text}\x1b[0m",
        fg.red, fg.green, fg.blue
    );
}

fn write_fg_bg(output: &mut String, fg: RgbColor, bg: RgbColor, text: &str) {
    let _ = write!(
        output,
        "\x1b[38;2;{};{};{};48;2;{};{};{}m{text}\x1b[0m",
        fg.red, fg.green, fg.blue, bg.red, bg.green, bg.blue
    );
}

fn write_bold_fg_bg(output: &mut String, fg: RgbColor, bg: RgbColor, text: &str) {
    let _ = write!(
        output,
        "\x1b[1;38;2;{};{};{};48;2;{};{};{}m{text}\x1b[0m",
        fg.red, fg.green, fg.blue, bg.red, bg.green, bg.blue
    );
}

const _: () = assert!(FRAME_HORIZONTAL_RULE.len() == FRAME_INTERIOR_WIDTH * 3);
