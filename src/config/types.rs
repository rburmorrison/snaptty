use std::num::{NonZeroU8, NonZeroU16};
use std::time::Duration;

use serde::Deserialize;

use crate::cli::{
    BackgroundSpec, CaptureSource, DimensionConstraint, OutputTargets, TimeoutSetting, WindowMode,
    WindowTheme,
};

/// Built-in default Kitty color theme name.
pub const DEFAULT_THEME: &str = "default-dark";
/// Built-in default window chrome theme.
pub const DEFAULT_WINDOW_THEME: WindowTheme = WindowTheme::Generic;
/// Built-in default window chrome mode.
pub const DEFAULT_WINDOW_MODE: WindowMode = WindowMode::Auto;
/// Built-in default maximum output row bound.
pub const DEFAULT_MAX_ROWS: NonZeroU16 = match NonZeroU16::new(40) {
    Some(value) => value,
    None => panic!("40 is non-zero"),
};
/// Built-in default maximum column width bound.
pub const DEFAULT_MAX_COLUMNS: NonZeroU16 = match NonZeroU16::new(100) {
    Some(value) => value,
    None => panic!("100 is non-zero"),
};
/// Built-in default synthetic command prompt prefix.
pub const DEFAULT_PROMPT: &str = "$ ";
/// Built-in default synthetic prompt visibility.
pub const DEFAULT_SHOW_PROMPT: bool = true;
/// Built-in default window title visibility.
pub const DEFAULT_SHOW_TITLE: bool = true;
/// Built-in default terminal font family.
pub const DEFAULT_FONT: &str = "JetBrains Mono";
/// Built-in default terminal font size in logical pixels.
pub const DEFAULT_FONT_SIZE_PIXELS: NonZeroU16 = match NonZeroU16::new(14) {
    Some(value) => value,
    None => panic!("14 is non-zero"),
};
/// Built-in default PNG rasterization scale factor.
pub const DEFAULT_SCALE_FACTOR: NonZeroU8 = match NonZeroU8::new(2) {
    Some(value) => value,
    None => panic!("2 is non-zero"),
};
/// Built-in default SVG text outlining setting.
pub const DEFAULT_OUTLINE_TEXT: bool = false;
/// Built-in default outer canvas padding in logical pixels.
pub const DEFAULT_PADDING_PIXELS: u32 = 24;
/// Built-in default window drop shadow visibility.
pub const DEFAULT_SHOW_SHADOW: bool = true;
/// Built-in default child execution timeout.
pub const DEFAULT_TIMEOUT: TimeoutSetting = TimeoutSetting::Limited(Duration::from_secs(30));
/// Built-in default timeout for subprocess-based clipboard backends (WSL PowerShell and Linux tools).
pub const DEFAULT_CLIPBOARD_TIMEOUT: TimeoutSetting =
    TimeoutSetting::Limited(Duration::from_secs(60));
/// Built-in default non-zero child exit code handling.
pub const DEFAULT_IGNORE_EXIT_CODE: bool = false;

/// Deserialized settings from a `config.toml` file.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    /// Kitty color theme name or `.conf` path.
    pub theme: Option<String>,
    /// Window chrome frame style.
    pub window_theme: Option<WindowTheme>,
    /// Window chrome light/dark variant selection.
    pub window_mode: Option<WindowMode>,
    /// Upper bound for auto-shrinking output rows.
    pub max_rows: Option<NonZeroU16>,
    /// Upper bound for auto-shrinking column width.
    pub max_columns: Option<NonZeroU16>,
    /// Prefix rendered before the displayed command on the synthetic prompt line.
    pub prompt: Option<String>,
    /// Whether to display the synthetic command prompt line by default.
    pub show_prompt: Option<bool>,
    /// Whether to display the window title text by default.
    pub show_title: Option<bool>,
    /// Font family name or `.ttf`/`.otf` path.
    pub font: Option<String>,
    /// Terminal font size in logical pixels.
    pub font_size: Option<NonZeroU16>,
    /// Rasterization scale factor for PNG output.
    pub scale: Option<NonZeroU8>,
    /// Outer canvas backdrop specification.
    pub background: Option<BackgroundSpec>,
    /// Outer canvas margin around the window in logical pixels.
    pub padding: Option<u32>,
    /// Whether to render the window drop shadow.
    pub shadow: Option<bool>,
    /// Whether to convert SVG text glyphs into vector paths.
    pub outline_text: Option<bool>,
    /// Maximum child command execution duration.
    pub timeout: Option<TimeoutSetting>,
    /// Maximum duration to wait for subprocess-based clipboard helpers (`"0"` disables).
    pub clipboard_timeout: Option<TimeoutSetting>,
    /// Whether to exit `0` even if the child command exits non-zero.
    pub ignore_exit_code: Option<bool>,
}

/// Resolved terminal grid sizing rules along both axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizingConfig {
    /// Output row constraint (fixed count or upper shrink bound).
    pub rows: DimensionConstraint,
    /// Column width constraint (fixed count or upper shrink bound).
    pub columns: DimensionConstraint,
}

/// Resolved synthetic command prompt line setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptDisplay {
    /// Omit the synthetic command prompt line.
    Hidden,
    /// Render the synthetic command prompt line with this prefix before the command.
    Shown {
        /// Prefix text rendered before the command.
        prefix: String,
    },
}

/// Resolved window title display policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleDisplay {
    /// Hide the window title text.
    Hidden,
    /// Derive the title from terminal OSC sequences or the executed command.
    Auto,
    /// Display an explicit window title.
    Explicit(String),
}

/// Resolved styling, typography, and rasterization settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StylingConfig {
    /// Window chrome frame theme.
    pub window_theme: WindowTheme,
    /// Window chrome light/dark variant mode.
    pub window_mode: WindowMode,
    /// Kitty color theme name or `.conf` path.
    pub theme: String,
    /// Outer canvas backdrop.
    pub background: BackgroundSpec,
    /// Outer canvas margin around the window in logical pixels.
    pub padding_pixels: u32,
    /// Whether to render the window drop shadow.
    pub show_shadow: bool,
    /// Font family name or `.ttf`/`.otf` path.
    pub font: String,
    /// Terminal font size in logical pixels.
    pub font_size_pixels: NonZeroU16,
    /// Rasterization scale factor for PNG output.
    pub scale_factor: NonZeroU8,
    /// Whether to convert SVG text glyphs into vector paths.
    pub outline_text: bool,
}

/// Resolved command or stdin capture settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionConfig {
    /// Target input source (command invocation or piped stdin).
    pub source: CaptureSource,
    /// Maximum execution or stdin read duration before aborting.
    pub timeout: TimeoutSetting,
    /// Whether to exit `0` even if the child exits non-zero.
    pub ignore_exit_code: bool,
}

/// Fully resolved configuration produced by merging defaults, `config.toml`, and CLI overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfig {
    /// Destination targets for the rendered capture.
    pub output: OutputTargets,
    /// Command execution parameters.
    pub execution: ExecutionConfig,
    /// Terminal dimension constraints.
    pub sizing: SizingConfig,
    /// Synthetic command prompt line display setting.
    pub prompt: PromptDisplay,
    /// Window title display policy.
    pub title: TitleDisplay,
    /// Visual styling and rasterization parameters.
    pub styling: StylingConfig,
    /// Whether to emit structured JSON metadata to stdout.
    pub json_output: bool,
    /// Maximum duration to wait for subprocess-based clipboard helpers.
    pub clipboard_timeout: TimeoutSetting,
}
