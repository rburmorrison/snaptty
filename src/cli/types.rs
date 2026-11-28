use std::num::{NonZeroU8, NonZeroU16};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use anyhow::Context as _;
use clap::ValueEnum;
use serde::Deserialize;

/// Supported rendered output file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// Rasterized Portable Network Graphics image.
    Png,
    /// Scalable Vector Graphics document.
    Svg,
}

/// Built-in window chrome frame styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize)]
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

/// Timeout policy for the child command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutSetting {
    /// Disable the execution timeout.
    Disabled,
    /// Terminate the child process if execution exceeds this duration.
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

/// Outer canvas backdrop specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundSpec {
    /// Transparent canvas behind the window frame.
    Transparent,
    /// Hexadecimal color (`#RGB`, `#RRGGBB`, or `#RRGGBBAA`).
    HexColor(String),
    /// CSS-style `linear-gradient(...)` backdrop specification.
    LinearGradient(String),
}

impl FromStr for BackgroundSpec {
    type Err = anyhow::Error;

    fn from_str(input: &str) -> anyhow::Result<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            anyhow::bail!("Background specification cannot be empty");
        }

        if trimmed.eq_ignore_ascii_case("transparent") {
            return Ok(Self::Transparent);
        }

        if let Some(hex_digits) = trimmed.strip_prefix('#') {
            let valid_length = matches!(hex_digits.len(), 3 | 6 | 8);
            let valid_digits = hex_digits
                .chars()
                .all(|character| character.is_ascii_hexdigit());
            if valid_length && valid_digits {
                return Ok(Self::HexColor(trimmed.to_owned()));
            }

            anyhow::bail!(
                "Invalid hex color `{trimmed}`. Expected `#RGB`, `#RRGGBB`, or `#RRGGBBAA`"
            );
        }

        if let Some(gradient_body) = strip_ascii_prefix_and_suffix(trimmed, "linear-gradient(", ")")
        {
            if gradient_body.trim().is_empty() {
                anyhow::bail!(
                    "Invalid background `{trimmed}`. `linear-gradient(...)` cannot be empty"
                );
            }

            return Ok(Self::LinearGradient(trimmed.to_owned()));
        }

        anyhow::bail!(
            "Invalid background `{trimmed}`. Expected `transparent`, a hex color (`#RGB`, `#RRGGBB`, or `#RRGGBBAA`), or `linear-gradient(...)`"
        )
    }
}

impl<'de> Deserialize<'de> for BackgroundSpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::from_str(&raw).map_err(serde::de::Error::custom)
    }
}

fn strip_ascii_prefix_and_suffix<'a>(
    value: &'a str,
    prefix: &str,
    suffix: &str,
) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    if !head.eq_ignore_ascii_case(prefix) {
        return None;
    }

    let without_prefix = value.get(prefix.len()..)?;
    without_prefix.strip_suffix(suffix)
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

/// Validated CLI options for running a command and capturing a screenshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOptions {
    /// Output destinations (at least one of file or clipboard).
    pub output: OutputTargets,
    /// Target command and execution mode.
    pub command: CommandInvocation,
    /// Optional execution timeout override.
    pub timeout: Option<TimeoutSetting>,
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
    /// Configuration file selection.
    pub config_source: ConfigSource,
}

/// Parsed top-level CLI action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Execute a command and produce a screenshot.
    Capture(Box<CaptureOptions>),
    /// Print available Kitty color themes and exit.
    ListThemes,
    /// Print available window themes and exit.
    ListWindowThemes,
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
