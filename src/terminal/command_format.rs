use unicode_width::UnicodeWidthChar as _;

use crate::cli::CommandInvocation;

use super::types::{CellAttributes, CellStyle, PositionedCell, TerminalColor, TerminalRow};

/// Formats a [`CommandInvocation`] into a human-readable command string for the synthetic
/// prompt line and automatic window title fallback.
#[must_use]
pub fn format_command_display(command: &CommandInvocation) -> String {
    match command {
        CommandInvocation::Shell { command, .. } => command.clone(),
        CommandInvocation::Direct { program, arguments } => {
            let mut formatted = format_shell_token(program);
            for argument in arguments {
                formatted.push(' ');
                formatted.push_str(&format_shell_token(argument));
            }
            formatted
        }
    }
}

/// Computes the unwrapped display width in terminal columns of `prefix` followed by
/// `command_text`.
#[must_use]
pub fn prompt_unwrapped_width_columns(prefix: &str, command_text: &str) -> u16 {
    let total: usize = prefix
        .chars()
        .chain(command_text.chars())
        .map(char_column_width)
        .sum();

    u16::try_from(total).unwrap_or(u16::MAX)
}

/// Builds wrapped [`TerminalRow`]s for the synthetic prompt line, styling `prefix` in bold ANSI
/// green (`color2`) and `command_text` in the theme default foreground.
#[must_use]
pub fn build_prompt_rows(prefix: &str, command_text: &str, wrap_columns: u16) -> Vec<TerminalRow> {
    let max_columns = wrap_columns.max(1);
    let prefix_style = CellStyle {
        foreground: TerminalColor::Ansi(2),
        background: TerminalColor::Default,
        attributes: CellAttributes {
            bold: true,
            ..CellAttributes::default()
        },
    };
    let command_style = CellStyle::default();

    let mut rows: Vec<TerminalRow> = Vec::new();
    let mut current_cells: Vec<PositionedCell> = Vec::new();
    let mut current_column: u16 = 0;

    let styled_chars = prefix
        .chars()
        .map(|ch| (ch, prefix_style))
        .chain(command_text.chars().map(|ch| (ch, command_style)));

    for (ch, style) in styled_chars {
        if ch == '\n' || ch == '\r' {
            push_prompt_row(&mut rows, &mut current_cells);
            current_column = 0;
            continue;
        }

        let raw_width = char_column_width(ch);
        if raw_width == 0 {
            if let Some(previous) = current_cells.last_mut() {
                previous.text.push(ch);
            }
            continue;
        }

        let cell_width = u16::try_from(raw_width).unwrap_or(1).min(max_columns);
        if current_column > 0 && current_column.saturating_add(cell_width) > max_columns {
            push_prompt_row(&mut rows, &mut current_cells);
            current_column = 0;
        }

        let width_u8 = u8::try_from(cell_width).unwrap_or(1);
        current_cells.push(PositionedCell {
            column: current_column,
            width_columns: width_u8,
            text: ch.to_string(),
            style,
        });
        current_column = current_column.saturating_add(cell_width);
    }

    if !current_cells.is_empty() || rows.is_empty() {
        push_prompt_row(&mut rows, &mut current_cells);
    }

    rows
}

fn push_prompt_row(rows: &mut Vec<TerminalRow>, cells: &mut Vec<PositionedCell>) {
    trim_trailing_plain_spaces(cells);
    rows.push(TerminalRow {
        cells: std::mem::take(cells),
    });
}

fn trim_trailing_plain_spaces(cells: &mut Vec<PositionedCell>) {
    while cells
        .last()
        .is_some_and(|cell| !cell.is_visually_occupied())
    {
        cells.pop();
    }
}

fn char_column_width(ch: char) -> usize {
    if ch.is_ascii() {
        usize::from(!ch.is_ascii_control())
    } else {
        ch.width().unwrap_or(1)
    }
}

fn format_shell_token(token: &str) -> String {
    if token.is_empty() {
        return String::from("''");
    }

    let safe_bare = token.chars().all(|ch| {
        ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '/' | ':' | '=' | '+' | '@')
    });
    if safe_bare {
        return token.to_owned();
    }

    let mut quoted = String::with_capacity(token.len() + 2);
    quoted.push('\'');
    for ch in token.chars() {
        if ch == '\'' {
            quoted.push_str("'\"'\"'");
        } else {
            quoted.push(ch);
        }
    }
    quoted.push('\'');
    quoted
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::cli::{CommandInvocation, ShellProgram};
    use crate::terminal::types::TerminalColor;

    use super::{build_prompt_rows, format_command_display, prompt_unwrapped_width_columns};

    #[test]
    fn formats_direct_and_shell_commands() {
        let direct = CommandInvocation::Direct {
            program: String::from("git"),
            arguments: vec![
                String::from("log"),
                String::from("--format=%h %s"),
                String::new(),
                String::from("it's"),
            ],
        };
        assert_eq!(
            format_command_display(&direct),
            "git log '--format=%h %s' '' 'it'\"'\"'s'"
        );

        let shell = CommandInvocation::Shell {
            shell: ShellProgram::Custom(PathBuf::from("/bin/zsh")),
            command: String::from("ls -la | head -n 5"),
        };
        assert_eq!(format_command_display(&shell), "ls -la | head -n 5");
    }

    #[test]
    fn builds_wrapped_styled_prompt_rows() {
        let rows = build_prompt_rows("$ ", "echo hello", 8);
        assert_eq!(rows.len(), 2);

        let first_text: String = rows[0]
            .cells
            .iter()
            .map(|cell| cell.text.as_str())
            .collect();
        let second_text: String = rows[1]
            .cells
            .iter()
            .map(|cell| cell.text.as_str())
            .collect();
        assert_eq!(first_text, "$ echo h");
        assert_eq!(second_text, "ello");

        assert!(rows[0].cells[0].style.attributes.bold);
        assert_eq!(rows[0].cells[0].style.foreground, TerminalColor::Ansi(2));
        assert!(!rows[0].cells[2].style.attributes.bold);
        assert_eq!(rows[0].cells[2].style.foreground, TerminalColor::Default);
    }

    #[test]
    fn measures_wide_prompt_width() {
        assert_eq!(prompt_unwrapped_width_columns("$ ", "echo 界"), 9);
    }
}
