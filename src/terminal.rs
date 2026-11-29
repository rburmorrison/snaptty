//! Pure VT100/ANSI screen extraction, sizing, and prompt/title layout.

mod command_format;
mod extract;
mod osc;
mod types;

pub use command_format::format_command_display;
pub use extract::{ScreenInput, extract_screen, extract_screen_with, normalize_line_endings};
pub use osc::extract_osc_window_title;
pub use types::{
    CellAttributes, CellStyle, PositionedCell, TerminalColor, TerminalDocument, TerminalRow,
};
