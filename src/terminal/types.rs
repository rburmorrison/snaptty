use crate::theme::RgbColor;

/// Terminal foreground or background color stored in a screen cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TerminalColor {
    /// Theme default foreground or transparent terminal background.
    #[default]
    Default,
    /// Standard 16-color ANSI palette entry (`0..16`).
    Ansi(u8),
    /// Extended 256-color palette entry (`16..=255`).
    Indexed(u8),
    /// 24-bit truecolor sRGB value.
    Rgb(RgbColor),
}

/// Text styling flags attached to a terminal cell.
#[expect(
    clippy::struct_excessive_bools,
    reason = "SGR text attributes are independent per-cell rendering flags"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CellAttributes {
    /// Bold / increased intensity (SGR 1).
    pub bold: bool,
    /// Faint / dimmed intensity (SGR 2).
    pub dim: bool,
    /// Italicized glyph style (SGR 3).
    pub italic: bool,
    /// Single underline decoration (SGR 4).
    pub underline: bool,
    /// Strikethrough decoration (SGR 9).
    pub strikethrough: bool,
    /// Swap resolved foreground and background colors (SGR 7).
    pub inverse: bool,
    /// Conceal glyph text while preserving cell box/background (SGR 8).
    pub hidden: bool,
}

/// Complete color and attribute style for a terminal cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct CellStyle {
    /// Foreground color before `inverse` resolution.
    pub foreground: TerminalColor,
    /// Background color before `inverse` resolution.
    pub background: TerminalColor,
    /// Text attributes.
    pub attributes: CellAttributes,
}

impl CellStyle {
    /// Returns `true` when this cell carries no background, inversion, or line decorations.
    #[must_use]
    pub const fn is_visually_plain_space(self) -> bool {
        matches!(self.background, TerminalColor::Default)
            && !self.attributes.inverse
            && !self.attributes.underline
            && !self.attributes.strikethrough
    }
}

/// Single positioned glyph cell in a terminal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionedCell {
    /// Zero-based starting column index within the row.
    pub column: u16,
    /// Display width in terminal columns (`1` for normal, `2` for wide characters).
    pub width_columns: u8,
    /// Text rendered in this cell (usually a single scalar, `" "` when blank).
    pub text: String,
    /// Cell colors and attributes.
    pub style: CellStyle,
}

impl PositionedCell {
    /// Returns `true` when this cell produces visible ink, background, or line decoration.
    #[must_use]
    pub fn is_visually_occupied(&self) -> bool {
        self.text != " " || !self.style.is_visually_plain_space()
    }

    /// Exclusive ending column coordinate (`column + width_columns`).
    #[must_use]
    pub fn end_column(&self) -> u16 {
        self.column.saturating_add(u16::from(self.width_columns))
    }
}

/// Extracted row of terminal cells with trailing unoccupied cells trimmed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TerminalRow {
    /// Ordered, non-overlapping cells up to the last occupied column.
    pub cells: Vec<PositionedCell>,
}

impl TerminalRow {
    /// Creates an empty terminal row.
    #[must_use]
    pub const fn empty() -> Self {
        Self { cells: Vec::new() }
    }

    /// Returns `true` when the row has no visually occupied cells.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Returns the exclusive column width occupied by this row.
    #[must_use]
    pub fn occupied_width_columns(&self) -> u16 {
        self.cells.last().map_or(0, PositionedCell::end_column)
    }
}

/// Sized, styled terminal snapshot ready for SVG/PNG rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalDocument {
    /// Resolved viewport width in character columns (`>= 1`).
    pub columns: u16,
    /// Wrapped synthetic command prompt rows rendered above command output.
    pub prompt_rows: Vec<TerminalRow>,
    /// Extracted, sized, and top-down truncated command output rows.
    pub output_rows: Vec<TerminalRow>,
    /// Number of occupied output rows omitted below [`Self::output_rows`].
    pub truncated_row_count: usize,
    /// Resolved window title, or `None` when `--no-title` hides it.
    pub title: Option<String>,
}

impl TerminalDocument {
    /// Total logical rows rendered inside the terminal viewport, including prompt and truncation
    /// footer rows.
    #[must_use]
    pub const fn total_rows(&self) -> usize {
        self.prompt_rows.len()
            + self.output_rows.len()
            + if self.truncated_row_count > 0 { 1 } else { 0 }
    }

    /// Returns the truncation indicator text when output was clipped, or `None` otherwise.
    #[must_use]
    pub fn truncation_footer_text(&self) -> Option<String> {
        match self.truncated_row_count {
            0 => None,
            1 => Some(String::from("… 1 more line")),
            count => Some(format!("… {count} more lines")),
        }
    }
}
