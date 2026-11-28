use avt::{Color as AvtColor, Pen as AvtPen, Row as AvtRow, ScreenKind, Terminal};

use crate::cli::{CommandInvocation, DimensionConstraint};
use crate::config::{PromptDisplay, ResolvedConfig, SizingConfig, TitleDisplay};
use crate::theme::RgbColor;

use super::command_format::{
    build_prompt_rows, format_command_display, prompt_unwrapped_width_columns,
};
use super::osc::extract_osc_window_title;
use super::types::{
    CellAttributes, CellStyle, PositionedCell, TerminalColor, TerminalDocument, TerminalRow,
};

/// Extracts a sized, styled [`TerminalDocument`] from raw PTY output bytes using `config`.
#[must_use]
pub fn extract_screen(raw_bytes: &[u8], config: &ResolvedConfig) -> TerminalDocument {
    extract_screen_with(
        raw_bytes,
        config.sizing,
        &config.prompt,
        &config.title,
        &config.execution.command,
    )
}

/// Extracts a sized, styled [`TerminalDocument`] from raw PTY bytes and explicit sizing/title
/// parameters.
#[must_use]
pub fn extract_screen_with(
    raw_bytes: &[u8],
    sizing: SizingConfig,
    prompt: &PromptDisplay,
    title: &TitleDisplay,
    command: &CommandInvocation,
) -> TerminalDocument {
    let pty_cols = usize::from(sizing.columns.get());
    let pty_rows = usize::from(sizing.rows.get());

    let mut terminal = match Terminal::with_scrollback(pty_cols, pty_rows, None) {
        Ok(term) => term,
        Err(invalid) => {
            unreachable!(
                "SizingConfig uses NonZeroU16 bounds, got {}x{}",
                invalid.cols, invalid.rows
            );
        }
    };

    let decoded = String::from_utf8_lossy(raw_bytes);
    terminal.feed(&*decoded);

    let mut extracted_rows = collect_screen_rows(&terminal);
    trim_trailing_empty_rows(&mut extracted_rows);

    let (output_rows, truncated_row_count) = apply_row_sizing(extracted_rows, sizing.rows, prompt);

    let command_display = format_command_display(command);
    let resolved_title = resolve_title(title, raw_bytes, &command_display);

    let truncation_footer_width = match truncated_row_count {
        0 => 0,
        1 => char_display_len("… 1 more line"),
        count => char_display_len(&format!("… {count} more lines")),
    };

    let prompt_width = match prompt {
        PromptDisplay::Hidden => 0,
        PromptDisplay::Shown { prefix } => prompt_unwrapped_width_columns(prefix, &command_display),
    };

    let output_width = output_rows
        .iter()
        .map(TerminalRow::occupied_width_columns)
        .max()
        .unwrap_or(0);

    let desired_columns = output_width.max(prompt_width).max(truncation_footer_width);
    let columns = match sizing.columns {
        DimensionConstraint::Fixed(fixed) => fixed.get(),
        DimensionConstraint::Max(max_cols) => desired_columns.clamp(1, max_cols.get()),
    };

    let prompt_rows = match prompt {
        PromptDisplay::Hidden => Vec::new(),
        PromptDisplay::Shown { prefix } => build_prompt_rows(prefix, &command_display, columns),
    };

    TerminalDocument {
        columns,
        prompt_rows,
        output_rows,
        truncated_row_count,
        title: resolved_title,
    }
}

fn collect_screen_rows(terminal: &Terminal) -> Vec<TerminalRow> {
    let screen = terminal.screen();

    match terminal.active_screen_kind() {
        ScreenKind::Alternate => screen.visible_rows().map(convert_avt_row).collect(),
        ScreenKind::Primary => screen.all_rows().map(convert_avt_row).collect(),
    }
}

fn convert_avt_row(row: &AvtRow) -> TerminalRow {
    let mut cells: Vec<PositionedCell> = Vec::new();

    for (column_index, cell) in row.cells().iter().enumerate() {
        let width_columns = cell.width();
        if width_columns == 0 {
            continue;
        }

        let Ok(column) = u16::try_from(column_index) else {
            break;
        };

        cells.push(PositionedCell {
            column,
            width_columns,
            text: cell.char().to_string(),
            style: convert_avt_pen(cell.pen()),
        });
    }

    while cells
        .last()
        .is_some_and(|cell| !cell.is_visually_occupied())
    {
        cells.pop();
    }

    TerminalRow { cells }
}

fn convert_avt_pen(pen: &AvtPen) -> CellStyle {
    CellStyle {
        foreground: convert_avt_color(pen.foreground()),
        background: convert_avt_color(pen.background()),
        attributes: CellAttributes {
            bold: pen.is_bold(),
            dim: pen.is_faint(),
            italic: pen.is_italic(),
            underline: pen.is_underline(),
            strikethrough: pen.is_strikethrough(),
            inverse: pen.is_inverse(),
            hidden: false,
        },
    }
}

const fn convert_avt_color(color: Option<AvtColor>) -> TerminalColor {
    match color {
        None => TerminalColor::Default,
        Some(AvtColor::Indexed(index)) if index < 16 => TerminalColor::Ansi(index),
        Some(AvtColor::Indexed(index)) => TerminalColor::Indexed(index),
        Some(AvtColor::RGB(rgb)) => TerminalColor::Rgb(RgbColor::new(rgb.r, rgb.g, rgb.b)),
    }
}

fn trim_trailing_empty_rows(rows: &mut Vec<TerminalRow>) {
    while rows.last().is_some_and(TerminalRow::is_empty) {
        rows.pop();
    }
}

fn apply_row_sizing(
    mut rows: Vec<TerminalRow>,
    constraint: DimensionConstraint,
    prompt: &PromptDisplay,
) -> (Vec<TerminalRow>, usize) {
    let total_occupied = rows.len();
    let row_limit = usize::from(constraint.get());
    let truncated_row_count = total_occupied.saturating_sub(row_limit);

    if rows.len() > row_limit {
        rows.truncate(row_limit);
    }

    match constraint {
        DimensionConstraint::Fixed(fixed) => {
            let target = usize::from(fixed.get());
            while rows.len() < target {
                rows.push(TerminalRow::empty());
            }
        }
        DimensionConstraint::Max(_) => {
            if rows.is_empty() && matches!(prompt, PromptDisplay::Hidden) {
                rows.push(TerminalRow::empty());
            }
        }
    }

    (rows, truncated_row_count)
}

fn resolve_title(policy: &TitleDisplay, raw_bytes: &[u8], command_display: &str) -> Option<String> {
    match policy {
        TitleDisplay::Hidden => None,
        TitleDisplay::Explicit(explicit) => Some(explicit.clone()),
        TitleDisplay::Auto => {
            Some(extract_osc_window_title(raw_bytes).unwrap_or_else(|| command_display.to_owned()))
        }
    }
}

fn char_display_len(text: &str) -> u16 {
    use unicode_width::UnicodeWidthStr as _;

    u16::try_from(text.width()).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use crate::cli::{CommandInvocation, DimensionConstraint};
    use crate::config::{PromptDisplay, SizingConfig, TitleDisplay};
    use crate::terminal::types::TerminalColor;
    use crate::theme::RgbColor;

    use super::extract_screen_with;

    fn nz(value: u16) -> NonZeroU16 {
        NonZeroU16::new(value).expect("test dimension must be non-zero")
    }

    fn echo_cmd(arg: &str) -> CommandInvocation {
        CommandInvocation::Direct {
            program: String::from("echo"),
            arguments: vec![arg.to_owned()],
        }
    }

    fn row_plain_text(row: &crate::terminal::TerminalRow) -> String {
        row.cells
            .iter()
            .map(|cell| cell.text.as_str())
            .collect::<String>()
    }

    #[test]
    fn extracts_sgr_attributes_and_colors() {
        let bytes = concat!(
            "\x1b[1;2;3;4;7;9;31;48;5;208;38;2;10;20;30mX\x1b[0m",
            "\x1b[2mD\x1b[0m",
            "\x1b[9mS\x1b[0m\r\n",
        )
        .as_bytes();

        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(10)),
            columns: DimensionConstraint::Max(nz(40)),
        };
        let doc = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Hidden,
            &echo_cmd("test"),
        );

        assert_eq!(doc.output_rows.len(), 1);
        let first = &doc.output_rows[0].cells[0];
        assert_eq!(first.text, "X");
        assert_eq!(
            first.style.foreground,
            TerminalColor::Rgb(RgbColor::new(10, 20, 30))
        );
        assert_eq!(first.style.background, TerminalColor::Indexed(208));
        assert!(first.style.attributes.dim);
        assert!(first.style.attributes.italic);
        assert!(first.style.attributes.underline);
        assert!(first.style.attributes.strikethrough);
        assert!(first.style.attributes.inverse);

        let second = &doc.output_rows[0].cells[1];
        assert!(second.style.attributes.dim);
        assert!(!second.style.attributes.bold);

        let third = &doc.output_rows[0].cells[2];
        assert!(third.style.attributes.strikethrough);
    }

    #[test]
    fn handles_wide_characters_and_preserves_columns() {
        let bytes = "a界b\r\n".as_bytes();
        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(10)),
            columns: DimensionConstraint::Max(nz(40)),
        };
        let doc = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Hidden,
            &echo_cmd("wide"),
        );

        assert_eq!(doc.columns, 4);
        let cells = &doc.output_rows[0].cells;
        assert_eq!(cells.len(), 3);
        assert_eq!(
            (
                cells[0].column,
                cells[0].width_columns,
                cells[0].text.as_str()
            ),
            (0, 1, "a")
        );
        assert_eq!(
            (
                cells[1].column,
                cells[1].width_columns,
                cells[1].text.as_str()
            ),
            (1, 2, "界")
        );
        assert_eq!(
            (
                cells[2].column,
                cells[2].width_columns,
                cells[2].text.as_str()
            ),
            (3, 1, "b")
        );
    }

    #[test]
    fn applies_max_rows_top_down_truncation_with_scrollback() {
        let bytes = b"line 1\r\nline 2\r\nline 3\r\nline 4\r\nline 5\r\nline 6\r\n";
        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(3)),
            columns: DimensionConstraint::Max(nz(40)),
        };
        let doc = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Shown {
                prefix: String::from("$ "),
            },
            &TitleDisplay::Auto,
            &echo_cmd("lines"),
        );

        assert_eq!(doc.output_rows.len(), 3);
        assert_eq!(row_plain_text(&doc.output_rows[0]), "line 1");
        assert_eq!(row_plain_text(&doc.output_rows[1]), "line 2");
        assert_eq!(row_plain_text(&doc.output_rows[2]), "line 3");
        assert_eq!(doc.truncated_row_count, 3);
        assert_eq!(
            doc.truncation_footer_text().as_deref(),
            Some("… 3 more lines")
        );
        // "… 3 more lines" is 14 columns wide, "line 1" is 6, "$ echo lines" is 12.
        assert_eq!(doc.columns, 14);
        assert_eq!(doc.total_rows(), 5);
    }

    #[test]
    fn fixed_rows_pads_short_output_and_keeps_fixed_columns() {
        let bytes = b"hi\r\n";
        let sizing = SizingConfig {
            rows: DimensionConstraint::Fixed(nz(4)),
            columns: DimensionConstraint::Fixed(nz(20)),
        };
        let doc = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Hidden,
            &echo_cmd("hi"),
        );

        assert_eq!(doc.columns, 20);
        assert_eq!(doc.output_rows.len(), 4);
        assert_eq!(row_plain_text(&doc.output_rows[0]), "hi");
        assert!(doc.output_rows[1].is_empty());
        assert!(doc.output_rows[3].is_empty());
        assert_eq!(doc.truncated_row_count, 0);
    }

    #[test]
    fn empty_output_without_prompt_keeps_one_blank_row() {
        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(10)),
            columns: DimensionConstraint::Max(nz(40)),
        };
        let doc = extract_screen_with(
            b"",
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Hidden,
            &echo_cmd("empty"),
        );

        assert_eq!(doc.columns, 1);
        assert_eq!(doc.output_rows.len(), 1);
        assert_eq!(doc.total_rows(), 1);
    }

    #[test]
    fn uses_active_alternate_screen_without_primary_scrollback() {
        let bytes = b"primary line 1\r\nprimary line 2\x1b[?1049h\x1b[Halt TUI";
        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(5)),
            columns: DimensionConstraint::Max(nz(30)),
        };
        let doc = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Auto,
            &echo_cmd("tui"),
        );

        assert_eq!(doc.output_rows.len(), 1);
        assert_eq!(row_plain_text(&doc.output_rows[0]), "alt TUI");
        assert_eq!(doc.truncated_row_count, 0);
    }

    #[test]
    fn resolves_title_precedence_explicit_then_osc_then_command() {
        let bytes = b"\x1b]2;OSC Title\x07ok\r\n";
        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(5)),
            columns: DimensionConstraint::Max(nz(40)),
        };

        let explicit = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Explicit(String::from("Override")),
            &echo_cmd("hi"),
        );
        assert_eq!(explicit.title.as_deref(), Some("Override"));

        let osc = extract_screen_with(
            bytes,
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Auto,
            &echo_cmd("hi"),
        );
        assert_eq!(osc.title.as_deref(), Some("OSC Title"));

        let fallback = extract_screen_with(
            b"ok\r\n",
            sizing,
            &PromptDisplay::Hidden,
            &TitleDisplay::Auto,
            &echo_cmd("hi"),
        );
        assert_eq!(fallback.title.as_deref(), Some("echo hi"));
    }

    #[test]
    fn prompt_participates_in_max_columns_and_wraps() {
        let sizing = SizingConfig {
            rows: DimensionConstraint::Max(nz(10)),
            columns: DimensionConstraint::Max(nz(10)),
        };
        let doc = extract_screen_with(
            b"ok\r\n",
            sizing,
            &PromptDisplay::Shown {
                prefix: String::from("$ "),
            },
            &TitleDisplay::Hidden,
            &echo_cmd("very-long-arg"),
        );

        assert_eq!(doc.columns, 10);
        assert_eq!(doc.prompt_rows.len(), 2);
        assert_eq!(row_plain_text(&doc.prompt_rows[0]), "$ echo ver");
        assert_eq!(row_plain_text(&doc.prompt_rows[1]), "y-long-arg");
    }
}
