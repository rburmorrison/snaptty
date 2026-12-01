use std::num::{NonZeroU8, NonZeroU16};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use anyhow::Context as _;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

pub use crate::background::BackgroundSpec;

/// Supported rendered output file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputFormat {
    /// Rasterized Portable Network Graphics image.
    Png,
    /// Scalable Vector Graphics document.
    Svg,
}

/// Supported shells for `--completions <SHELL>` script generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    /// Bash shell (`bash`).
    Bash,
    /// Z shell (`zsh`).
    Zsh,
    /// Fish shell (`fish`).
    Fish,
    /// PowerShell (`powershell`).
    Powershell,
}

/// Built-in window chrome frame styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowTheme {
    /// Clean, platform-neutral window frame.
    Generic,
    /// macOS terminal style with traffic-light controls.
    Macos,
    /// Windows Terminal style with caption controls.
    Windows,
    /// GNOME / Adwaita style headerbar.
    Linux,
    /// Tactile matte hardware bezel with recessed terminal well and SNAPTTY branding.
    Teletype,
}

/// Window chrome color mode selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowMode {
    /// Derive light or dark chrome from the color theme background luminance.
    Auto,
    /// Force the light window chrome variant.
    Light,
    /// Force the dark window chrome variant.
    Dark,
}

/// Timeout policy for command execution, stdin capture, and clipboard helper subprocesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutSetting {
    /// Disable the timeout.
    Disabled,
    /// Abort or terminate if the operation exceeds this duration.
    Limited(Duration),
}

impl FromStr for TimeoutSetting {
    type Err = anyhow::Error;

    fn from_str(input: &str) -> anyhow::Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            anyhow::bail!("Timeout duration cannot be empty");
        }

        if trimmed == "0" {
            return Ok(Self::Disabled);
        }

        let duration = humantime::parse_duration(trimmed)
            .with_context(|| format!("Invalid timeout duration `{trimmed}`"))?;

        if duration.is_zero() {
            Ok(Self::Disabled)
        } else {
            Ok(Self::Limited(duration))
        }
    }
}

impl<'de> Deserialize<'de> for TimeoutSetting {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::from_str(&raw).map_err(serde::de::Error::custom)
    }
}

/// Terminal dimension override along a single axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionConstraint {
    /// Fixed row or column count.
    Fixed(NonZeroU16),
    /// Maximum row or column count when auto-shrinking.
    Max(NonZeroU16),
}

impl DimensionConstraint {
    /// Returns the underlying cell count for either a fixed or maximum bound.
    #[must_use]
    pub const fn get(self) -> u16 {
        match self {
            Self::Fixed(value) | Self::Max(value) => value.get(),
        }
    }
}

/// CLI override for the synthetic command prompt line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptOverride {
    /// Hide the synthetic command prompt line.
    Hidden,
    /// Show the synthetic command prompt line using the configured or default prefix.
    DefaultPrefix,
    /// Show the synthetic command prompt line with an explicit prefix.
    ExplicitPrefix(String),
}

/// CLI override for window title visibility and text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleOverride {
    /// Hide the window title text.
    Hidden,
    /// Enable title display using automatic resolution.
    Auto,
    /// Display an explicit window title.
    Explicit(String),
}

/// Source for configuration file loading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigSource {
    /// Use the platform default `config.toml` location.
    Default,
    /// Load configuration from an explicit TOML path.
    File(PathBuf),
    /// Ignore `config.toml` and skip first-run config creation.
    Disabled,
}

/// Shell executable selection when running under `--shell`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellProgram {
    /// Resolve the platform default shell.
    Default,
    /// Invoke a specific shell executable path.
    Custom(PathBuf),
}

/// Target command invocation mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandInvocation {
    /// Execute a program directly via `argv` without shell interpolation.
    Direct {
        /// Executable name or path.
        program: String,
        /// Positional arguments passed to the executable.
        arguments: Vec<String>,
    },
    /// Execute the command through a system shell.
    Shell {
        /// Shell executable to invoke.
        shell: ShellProgram,
        /// Raw command string passed to the shell.
        command: String,
    },
}

/// Whether standard input is attached to an interactive terminal or piped/redirected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdinKind {
    /// Standard input is an interactive terminal (TTY).
    Terminal,
    /// Standard input is piped or redirected from a non-terminal source.
    Piped,
}

/// Input source from which `snaptty` obtains terminal output to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureSource {
    /// Execute a command inside a pseudo-terminal.
    Command(CommandInvocation),
    /// Read pre-captured output bytes from standard input.
    Stdin,
}

/// Resolved file output target and format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOutput {
    /// Destination path for the rendered screenshot.
    pub path: PathBuf,
    /// Output encoding format (explicit or inferred from `path`).
    pub format: OutputFormat,
}

/// Destination targets requested for a capture run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputTargets {
    /// Optional image file output destination.
    pub file: Option<FileOutput>,
    /// Whether to copy the rendered PNG image to the clipboard.
    pub clipboard: bool,
}

/// Validated CLI options for running a command or reading stdin and capturing a screenshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOptions {
    /// Output destinations (at least one of file or clipboard).
    pub output: OutputTargets,
    /// Input source (executed command or piped standard input).
    pub source: CaptureSource,
    /// Optional execution timeout override.
    pub timeout: Option<TimeoutSetting>,
    /// Optional clipboard subprocess timeout override.
    pub clipboard_timeout: Option<TimeoutSetting>,
    /// Optional override for exiting `0` even if the child exits non-zero.
    pub ignore_exit_code: Option<bool>,
    /// Fixed or bounded row count override.
    pub rows: Option<DimensionConstraint>,
    /// Fixed or bounded column count override.
    pub columns: Option<DimensionConstraint>,
    /// Synthetic command prompt line override.
    pub prompt: Option<PromptOverride>,
    /// Window title override.
    pub title: Option<TitleOverride>,
    /// Window chrome frame theme override.
    pub window_theme: Option<WindowTheme>,
    /// Window chrome light/dark mode override.
    pub window_mode: Option<WindowMode>,
    /// Kitty color theme name or `.conf` path override.
    pub theme: Option<String>,
    /// Outer canvas backdrop override.
    pub background: Option<BackgroundSpec>,
    /// Outer canvas margin around the window in logical pixels.
    pub padding_pixels: Option<u32>,
    /// Whether to render the window drop shadow.
    pub show_shadow: Option<bool>,
    /// Font family name or `.ttf`/`.otf` path override.
    pub font: Option<String>,
    /// Terminal font size override in logical pixels.
    pub font_size_pixels: Option<NonZeroU16>,
    /// Rasterization scale factor override for PNG output.
    pub scale_factor: Option<NonZeroU8>,
    /// Whether to convert SVG text glyphs into vector paths.
    pub outline_text: Option<bool>,
    /// Whether to emit structured JSON metadata to stdout.
    pub json_output: bool,
    /// Configuration file selection.
    pub config_source: ConfigSource,
}

/// Parsed top-level CLI action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Execute a command and produce a screenshot.
    Capture(Box<CaptureOptions>),
    /// Print available Kitty color themes and exit.
    ListThemes {
        /// Emit structured JSON instead of human-readable text.
        json: bool,
    },
    /// Print available window themes and exit.
    ListWindowThemes {
        /// Emit structured JSON instead of human-readable text.
        json: bool,
    },
    /// Print a shell completion script and exit.
    Completions(CompletionShell),
}

/// Infers an [`OutputFormat`] from a file path extension case-insensitively.
#[must_use]
pub fn infer_output_format(path: &Path) -> Option<OutputFormat> {
    let extension = path.extension()?.to_str()?;

    if extension.eq_ignore_ascii_case("png") {
        Some(OutputFormat::Png)
    } else if extension.eq_ignore_ascii_case("svg") {
        Some(OutputFormat::Svg)
    } else {
        None
    }
}
