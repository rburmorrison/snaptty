use std::num::{NonZeroU8, NonZeroU16};
use std::path::PathBuf;

use clap::{Args, Parser, ValueHint};

use super::types::{
    BackgroundSpec, CompletionShell, OutputFormat, TimeoutSetting, WindowMode, WindowTheme,
};

#[derive(Parser, Debug)]
#[command(
    name = "snaptty",
    version,
    about = "Create styled screenshots from CLI commands or piped stdin"
)]
pub(super) struct RawArgs {
    #[command(flatten)]
    pub(super) output: OutputArgs,

    #[command(flatten)]
    pub(super) execution: ExecutionArgs,

    #[command(flatten)]
    pub(super) sizing: SizingArgs,

    #[command(flatten)]
    pub(super) prompt: PromptArgs,

    #[command(flatten)]
    pub(super) title: TitleArgs,

    #[command(flatten)]
    pub(super) styling: StylingArgs,

    #[command(flatten)]
    pub(super) config_discovery: ConfigDiscoveryArgs,

    /// Command and arguments to execute (omit to read piped stdin; `--` is optional unless the command starts with `-`)
    #[arg(trailing_var_arg = true, num_args = 0.., value_name = "COMMAND")]
    pub(super) target_command: Vec<String>,
}

#[derive(Args, Debug)]
#[command(next_help_heading = "Output")]
pub(super) struct OutputArgs {
    /// Write the rendered image to PATH (.png or .svg)
    #[arg(short, long, value_name = "PATH", value_hint = ValueHint::FilePath)]
    pub(super) output: Option<PathBuf>,

    /// Override output format inferred from --output extension
    #[arg(long, value_enum, value_name = "FORMAT", requires = "output")]
    pub(super) format: Option<OutputFormat>,

    /// Copy the rendered PNG image to the system clipboard
    #[arg(short, long)]
    pub(super) clipboard: bool,

    /// Maximum time to wait for subprocess clipboard helpers (`0` disables)
    #[arg(long, value_name = "DURATION", requires = "clipboard")]
    pub(super) clipboard_timeout: Option<TimeoutSetting>,

    /// Print structured JSON metadata to stdout
    #[arg(long)]
    pub(super) json: bool,
}

#[derive(Args, Debug)]
#[command(next_help_heading = "Command Execution")]
pub(super) struct ExecutionArgs {
    /// Execute the command through a system shell (use `--shell=<SHELL>` to pick a shell)
    #[expect(
        clippy::option_option,
        reason = "clap derive uses Option<Option<T>> to distinguish omitted, --shell, and --shell=<SHELL>"
    )]
    #[arg(
        long,
        value_name = "SHELL",
        num_args = 0..=1,
        require_equals = true,
        value_hint = ValueHint::ExecutablePath
    )]
    pub(super) shell: Option<Option<PathBuf>>,

    /// Maximum execution or stdin read time before aborting (`0` disables)
    #[arg(long, value_name = "DURATION")]
    pub(super) timeout: Option<TimeoutSetting>,

    /// Exit 0 even if the executed command exits with a non-zero status
    #[arg(long, conflicts_with = "no_ignore_exit_code")]
    pub(super) ignore_exit_code: bool,

    /// Propagate the executed command's non-zero exit code (overrides config.toml)
    #[arg(long, conflicts_with = "ignore_exit_code")]
    pub(super) no_ignore_exit_code: bool,
}

#[derive(Args, Clone, Copy, Debug)]
#[command(next_help_heading = "Sizing")]
pub(super) struct SizingArgs {
    /// Fixed output row count override
    #[arg(
        long,
        value_name = "ROWS",
        allow_negative_numbers = true,
        conflicts_with = "max_rows"
    )]
    pub(super) rows: Option<NonZeroU16>,

    /// Fixed column width override
    #[arg(
        long,
        value_name = "COLUMNS",
        allow_negative_numbers = true,
        conflicts_with = "max_columns"
    )]
    pub(super) columns: Option<NonZeroU16>,

    /// Upper bound for auto-shrinking output rows
    #[arg(
        long,
        value_name = "ROWS",
        allow_negative_numbers = true,
        conflicts_with = "rows"
    )]
    pub(super) max_rows: Option<NonZeroU16>,

    /// Upper bound for auto-shrinking column width
    #[arg(
        long,
        value_name = "COLUMNS",
        allow_negative_numbers = true,
        conflicts_with = "columns"
    )]
    pub(super) max_columns: Option<NonZeroU16>,
}

#[derive(Args, Debug)]
#[command(next_help_heading = "Prompt & Title")]
pub(super) struct PromptArgs {
    /// Show the synthetic command prompt line (use `--prompt=<TEXT>` to set the prefix)
    #[expect(
        clippy::option_option,
        reason = "clap derive uses Option<Option<T>> to distinguish omitted, --prompt, and --prompt=<TEXT>"
    )]
    #[arg(
        long,
        value_name = "TEXT",
        num_args = 0..=1,
        require_equals = true,
        conflicts_with = "no_prompt"
    )]
    pub(super) prompt: Option<Option<String>>,

    /// Hide the synthetic command prompt line
    #[arg(long, conflicts_with = "prompt")]
    pub(super) no_prompt: bool,
}

#[derive(Args, Debug)]
#[command(next_help_heading = "Prompt & Title")]
pub(super) struct TitleArgs {
    /// Show the window title text (use `--title=<TEXT>` for an explicit title)
    #[expect(
        clippy::option_option,
        reason = "clap derive uses Option<Option<T>> to distinguish omitted, --title, and --title=<TEXT>"
    )]
    #[arg(
        long,
        value_name = "TEXT",
        num_args = 0..=1,
        require_equals = true,
        conflicts_with = "no_title"
    )]
    pub(super) title: Option<Option<String>>,

    /// Hide the window title text
    #[arg(long, conflicts_with = "title")]
    pub(super) no_title: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "clap derive requires independent bool fields for CLI flags and negated overrides"
)]
#[derive(Args, Debug)]
#[command(next_help_heading = "Styling & Rendering")]
pub(super) struct StylingArgs {
    /// Window chrome theme
    #[arg(long, value_enum, value_name = "NAME")]
    pub(super) window_theme: Option<WindowTheme>,

    /// Window chrome variant
    #[arg(long, value_enum, value_name = "MODE")]
    pub(super) window_mode: Option<WindowMode>,

    /// Kitty color theme name or path to a `.conf` file
    #[arg(long, value_name = "NAME_OR_PATH")]
    pub(super) theme: Option<String>,

    /// Outer canvas backdrop (`transparent`, hex color, or `linear-gradient(...)`)
    #[arg(long, value_name = "SPEC", conflicts_with = "no_background")]
    pub(super) background: Option<BackgroundSpec>,

    /// Use a transparent outer canvas backdrop (overrides config.toml)
    #[arg(long, conflicts_with = "background")]
    pub(super) no_background: bool,

    /// Outer canvas margin around the window in logical pixels
    #[arg(long, value_name = "PX", allow_negative_numbers = true)]
    pub(super) padding: Option<u32>,

    /// Enable the window drop shadow (overrides config.toml)
    #[arg(long, conflicts_with = "no_shadow")]
    pub(super) shadow: bool,

    /// Disable the window drop shadow
    #[arg(long, conflicts_with = "shadow")]
    pub(super) no_shadow: bool,

    /// Font family name or path to a `.ttf`/`.otf` font file
    #[arg(long, value_name = "NAME_OR_PATH")]
    pub(super) font: Option<String>,

    /// Terminal font size in logical pixels
    #[arg(long, value_name = "PX", allow_negative_numbers = true)]
    pub(super) font_size: Option<NonZeroU16>,

    /// Rasterization scale factor for PNG output
    #[arg(long, value_name = "FACTOR", allow_negative_numbers = true)]
    pub(super) scale: Option<NonZeroU8>,

    /// Convert SVG text glyphs into vector paths for font-independent SVGs
    #[arg(long, conflicts_with = "no_outline_text")]
    pub(super) outline_text: bool,

    /// Keep SVG text as `<text>` elements (overrides config.toml)
    #[arg(long, conflicts_with = "outline_text")]
    pub(super) no_outline_text: bool,
}

#[derive(Args, Debug)]
#[command(next_help_heading = "Configuration & Discovery")]
pub(super) struct ConfigDiscoveryArgs {
    /// Load configuration from a specific TOML file instead of the default location
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with = "no_config",
        value_hint = ValueHint::FilePath
    )]
    pub(super) config: Option<PathBuf>,

    /// Ignore config.toml and skip first-run config creation
    #[arg(long, conflicts_with = "config")]
    pub(super) no_config: bool,

    /// Print available bundled and discovered Kitty color themes and exit
    #[arg(long, conflicts_with = "list_window_themes")]
    pub(super) list_themes: bool,

    /// Print available window themes and exit
    #[arg(long, conflicts_with = "list_themes")]
    pub(super) list_window_themes: bool,

    /// Print shell completion script for SHELL and exit
    #[arg(long, value_enum, value_name = "SHELL", exclusive = true)]
    pub(super) completions: Option<CompletionShell>,
}
