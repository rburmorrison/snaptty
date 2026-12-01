//! Command-line interface parsing and validation.

mod args;
mod completions;
mod types;

use std::ffi::OsString;
use std::fmt;
use std::io::{self, IsTerminal as _};
use std::num::NonZeroU16;

use clap::error::ErrorKind;
use clap::{CommandFactory as _, Parser as _};

use args::{
    ConfigDiscoveryArgs, ExecutionArgs, OutputArgs, PromptArgs, RawArgs, SizingArgs, StylingArgs,
    TitleArgs,
};
pub use completions::generate_completions;
pub use types::{
    Action, BackgroundSpec, CaptureOptions, CaptureSource, CommandInvocation, CompletionShell,
    ConfigSource, DimensionConstraint, FileOutput, OutputFormat, OutputTargets, PromptOverride,
    ShellProgram, StdinKind, TimeoutSetting, TitleOverride, WindowMode, WindowTheme,
    infer_output_format,
};

/// Parses process command-line arguments into a validated [`Action`], exiting on failure.
#[must_use]
pub fn parse() -> Action {
    let stdin_kind = if io::stdin().is_terminal() {
        StdinKind::Terminal
    } else {
        StdinKind::Piped
    };

    match try_parse_from_with_stdin(std::env::args_os(), stdin_kind) {
        Ok(action) => action,
        Err(error) => error.exit(),
    }
}

/// Parses an explicit argument iterator into a validated [`Action`], assuming terminal `stdin`.
///
/// # Errors
///
/// Returns a [`clap::Error`] if argument syntax, flag constraints, or semantic validation fail.
pub fn try_parse_from<I, T>(arguments: I) -> Result<Action, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    try_parse_from_with_stdin(arguments, StdinKind::Terminal)
}

/// Parses an explicit argument iterator into a validated [`Action`] using `stdin_kind` to
/// decide whether omitting the target command enters stdin pipe mode.
///
/// # Errors
///
/// Returns a [`clap::Error`] if argument syntax, flag constraints, or semantic validation fail.
pub fn try_parse_from_with_stdin<I, T>(
    arguments: I,
    stdin_kind: StdinKind,
) -> Result<Action, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let raw = RawArgs::try_parse_from(arguments)?;

    validate(raw, stdin_kind)
}

fn cli_error(kind: ErrorKind, message: impl fmt::Display) -> clap::Error {
    RawArgs::command().error(kind, message)
}

fn validate(raw: RawArgs, stdin_kind: StdinKind) -> Result<Action, clap::Error> {
    if let Some(shell) = raw.config_discovery.completions {
        return Ok(Action::Completions(shell));
    }

    if raw.config_discovery.list_themes {
        ensure_no_capture_args_with_discovery(&raw, "--list-themes")?;
        return Ok(Action::ListThemes {
            json: raw.output.json,
        });
    }

    if raw.config_discovery.list_window_themes {
        ensure_no_capture_args_with_discovery(&raw, "--list-window-themes")?;
        return Ok(Action::ListWindowThemes {
            json: raw.output.json,
        });
    }

    let json_output = raw.output.json;
    let clipboard_timeout = raw.output.clipboard_timeout;
    let output = resolve_output_targets(raw.output)?;
    let timeout = raw.execution.timeout;
    let ignore_exit_code = resolve_toggle(
        raw.execution.ignore_exit_code,
        raw.execution.no_ignore_exit_code,
    );
    let source = resolve_source(raw.execution, &raw.prompt, raw.target_command, stdin_kind)?;

    ensure_non_empty(raw.styling.theme.as_deref(), "--theme")?;
    ensure_non_empty(raw.styling.font.as_deref(), "--font")?;

    Ok(Action::Capture(Box::new(CaptureOptions {
        output,
        source,
        timeout,
        clipboard_timeout,
        ignore_exit_code,
        rows: resolve_dimension(raw.sizing.rows, raw.sizing.max_rows),
        columns: resolve_dimension(raw.sizing.columns, raw.sizing.max_columns),
        prompt: resolve_prompt(raw.prompt),
        title: resolve_title(raw.title),
        window_theme: raw.styling.window_theme,
        window_mode: raw.styling.window_mode,
        theme: raw.styling.theme,
        background: resolve_background(raw.styling.background, raw.styling.no_background),
        padding_pixels: raw.styling.padding,
        show_shadow: resolve_toggle(raw.styling.shadow, raw.styling.no_shadow),
        font: raw.styling.font,
        font_size_pixels: raw.styling.font_size,
        scale_factor: raw.styling.scale,
        outline_text: resolve_toggle(raw.styling.outline_text, raw.styling.no_outline_text),
        json_output,
        config_source: resolve_config_source(raw.config_discovery),
    })))
}

fn ensure_no_capture_args_with_discovery(
    raw: &RawArgs,
    discovery_flag: &str,
) -> Result<(), clap::Error> {
    if let Some(flag) = first_conflicting_capture_flag(raw) {
        return Err(cli_error(
            ErrorKind::ArgumentConflict,
            format!("Option {discovery_flag} cannot be combined with {flag}"),
        ));
    }

    if !raw.target_command.is_empty() {
        return Err(cli_error(
            ErrorKind::ArgumentConflict,
            format!("Option {discovery_flag} cannot be combined with target command arguments"),
        ));
    }

    Ok(())
}

fn first_conflicting_capture_flag(raw: &RawArgs) -> Option<&'static str> {
    let RawArgs {
        output,
        execution,
        sizing,
        prompt,
        title,
        styling,
        config_discovery,
        target_command: _,
    } = raw;

    let OutputArgs {
        output: output_path,
        format,
        clipboard,
        clipboard_timeout,
        json: _,
    } = output;
    let ExecutionArgs {
        shell,
        timeout,
        ignore_exit_code,
        no_ignore_exit_code,
    } = execution;
    let SizingArgs {
        rows,
        columns,
        max_rows,
        max_columns,
    } = sizing;
    let PromptArgs { prompt, no_prompt } = prompt;
    let TitleArgs { title, no_title } = title;
    let StylingArgs {
        window_theme,
        window_mode,
        theme,
        background,
        no_background,
        padding,
        shadow,
        no_shadow,
        font,
        font_size,
        scale,
        outline_text,
        no_outline_text,
    } = styling;
    let ConfigDiscoveryArgs {
        config,
        no_config,
        list_themes: _,
        list_window_themes: _,
        completions: _,
    } = config_discovery;

    [
        (output_path.is_some(), "--output"),
        (format.is_some(), "--format"),
        (*clipboard, "--clipboard"),
        (clipboard_timeout.is_some(), "--clipboard-timeout"),
        (shell.is_some(), "--shell"),
        (timeout.is_some(), "--timeout"),
        (*ignore_exit_code, "--ignore-exit-code"),
        (*no_ignore_exit_code, "--no-ignore-exit-code"),
        (rows.is_some(), "--rows"),
        (columns.is_some(), "--columns"),
        (max_rows.is_some(), "--max-rows"),
        (max_columns.is_some(), "--max-columns"),
        (prompt.is_some(), "--prompt"),
        (*no_prompt, "--no-prompt"),
        (title.is_some(), "--title"),
        (*no_title, "--no-title"),
        (window_theme.is_some(), "--window-theme"),
        (window_mode.is_some(), "--window-mode"),
        (theme.is_some(), "--theme"),
        (background.is_some(), "--background"),
        (*no_background, "--no-background"),
        (padding.is_some(), "--padding"),
        (*shadow, "--shadow"),
        (*no_shadow, "--no-shadow"),
        (font.is_some(), "--font"),
        (font_size.is_some(), "--font-size"),
        (scale.is_some(), "--scale"),
        (*outline_text, "--outline-text"),
        (*no_outline_text, "--no-outline-text"),
        (config.is_some(), "--config"),
        (*no_config, "--no-config"),
    ]
    .into_iter()
    .find_map(|(is_present, flag)| is_present.then_some(flag))
}

fn ensure_non_empty(value: Option<&str>, flag_name: &str) -> Result<(), clap::Error> {
    if let Some(text) = value
        && text.trim().is_empty()
    {
        return Err(cli_error(
            ErrorKind::ValueValidation,
            format!("Option {flag_name} cannot be empty"),
        ));
    }

    Ok(())
}

fn resolve_output_targets(args: OutputArgs) -> Result<OutputTargets, clap::Error> {
    if args.output.is_none() && !args.clipboard {
        return Err(cli_error(
            ErrorKind::MissingRequiredArgument,
            "At least one output target is required: pass --output <PATH> or --clipboard",
        ));
    }

    let file = match args.output {
        Some(path) => {
            let Some(format) = args.format.or_else(|| infer_output_format(&path)) else {
                return Err(cli_error(
                    ErrorKind::ValueValidation,
                    format!(
                        "Cannot infer output format from `{}`. Use a `.png`/`.svg` extension or pass `--format png|svg`",
                        path.display()
                    ),
                ));
            };

            Some(FileOutput { path, format })
        }
        None => None,
    };

    Ok(OutputTargets {
        file,
        clipboard: args.clipboard,
    })
}

fn resolve_source(
    execution: ExecutionArgs,
    prompt: &PromptArgs,
    target_command: Vec<String>,
    stdin_kind: StdinKind,
) -> Result<CaptureSource, clap::Error> {
    let shell_flag = &execution.shell;

    if let Some(Some(shell_path)) = shell_flag
        && shell_path.as_os_str().is_empty()
    {
        return Err(cli_error(
            ErrorKind::ValueValidation,
            "Option --shell=<SHELL> requires a non-empty shell path",
        ));
    }

    if target_command.is_empty() {
        return match stdin_kind {
            StdinKind::Terminal => Err(cli_error(
                ErrorKind::MissingRequiredArgument,
                "A target command or piped stdin input is required (e.g. `snaptty -o out.png -- ls` or `ls | snaptty -o out.png`)",
            )),
            StdinKind::Piped => {
                validate_stdin_flags(&execution, prompt)?;
                Ok(CaptureSource::Stdin)
            }
        };
    }

    if let Some(shell_override) = execution.shell {
        if target_command.len() > 1 {
            return Err(cli_error(
                ErrorKind::TooManyValues,
                "Option --shell expects a single command string (e.g. `snaptty -o out.png --shell -- \"ls -la\"`). Omit `--shell` to pass arguments directly",
            ));
        }

        let command = target_command.into_iter().next().unwrap_or_default();
        if command.trim().is_empty() {
            return Err(cli_error(
                ErrorKind::ValueValidation,
                "Target command cannot be empty",
            ));
        }

        let shell = shell_override.map_or(ShellProgram::Default, ShellProgram::Custom);

        return Ok(CaptureSource::Command(CommandInvocation::Shell {
            shell,
            command,
        }));
    }

    let mut tokens = target_command.into_iter();
    let program = tokens.next().unwrap_or_default();
    if program.trim().is_empty() {
        return Err(cli_error(
            ErrorKind::ValueValidation,
            "Target command cannot be empty",
        ));
    }

    Ok(CaptureSource::Command(CommandInvocation::Direct {
        program,
        arguments: tokens.collect(),
    }))
}

fn validate_stdin_flags(execution: &ExecutionArgs, prompt: &PromptArgs) -> Result<(), clap::Error> {
    let rejected_flag = [
        (execution.shell.is_some(), "--shell"),
        (execution.ignore_exit_code, "--ignore-exit-code"),
        (execution.no_ignore_exit_code, "--no-ignore-exit-code"),
        (prompt.prompt.is_some(), "--prompt"),
    ]
    .into_iter()
    .find_map(|(is_present, flag)| is_present.then_some(flag));

    if let Some(flag) = rejected_flag {
        return Err(cli_error(
            ErrorKind::ArgumentConflict,
            format!(
                "Option {flag} cannot be used when reading piped input from stdin without a target command"
            ),
        ));
    }

    Ok(())
}

fn resolve_prompt(args: PromptArgs) -> Option<PromptOverride> {
    if args.no_prompt {
        return Some(PromptOverride::Hidden);
    }

    args.prompt.map(|prompt_value| {
        prompt_value.map_or(
            PromptOverride::DefaultPrefix,
            PromptOverride::ExplicitPrefix,
        )
    })
}

fn resolve_title(args: TitleArgs) -> Option<TitleOverride> {
    if args.no_title {
        return Some(TitleOverride::Hidden);
    }

    args.title
        .map(|title_value| title_value.map_or(TitleOverride::Auto, TitleOverride::Explicit))
}

fn resolve_config_source(args: ConfigDiscoveryArgs) -> ConfigSource {
    if args.no_config {
        ConfigSource::Disabled
    } else if let Some(path) = args.config {
        ConfigSource::File(path)
    } else {
        ConfigSource::Default
    }
}

fn resolve_background(
    background: Option<BackgroundSpec>,
    no_background: bool,
) -> Option<BackgroundSpec> {
    if no_background {
        Some(BackgroundSpec::Transparent)
    } else {
        background
    }
}

const fn resolve_toggle(enable: bool, disable: bool) -> Option<bool> {
    match (enable, disable) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

const fn resolve_dimension(
    fixed: Option<NonZeroU16>,
    max: Option<NonZeroU16>,
) -> Option<DimensionConstraint> {
    match (fixed, max) {
        (Some(value), None) => Some(DimensionConstraint::Fixed(value)),
        (None, Some(value)) => Some(DimensionConstraint::Max(value)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU8, NonZeroU16};
    use std::path::PathBuf;
    use std::time::Duration;

    use clap::error::ErrorKind;

    use super::*;

    fn parse_capture_with_stdin(arguments: &[&str], stdin_kind: StdinKind) -> CaptureOptions {
        let mut command_line = vec!["snaptty"];
        command_line.extend_from_slice(arguments);

        let action = try_parse_from_with_stdin(command_line, stdin_kind)
            .expect("expected CLI arguments to parse");
        match action {
            Action::Capture(options) => *options,
            Action::ListThemes { .. }
            | Action::ListWindowThemes { .. }
            | Action::Completions(_) => {
                panic!("expected Capture action, got discovery action")
            }
        }
    }

    fn parse_capture(arguments: &[&str]) -> CaptureOptions {
        parse_capture_with_stdin(arguments, StdinKind::Terminal)
    }

    fn parse_err_with_stdin(arguments: &[&str], stdin_kind: StdinKind) -> clap::Error {
        let mut command_line = vec!["snaptty"];
        command_line.extend_from_slice(arguments);

        try_parse_from_with_stdin(command_line, stdin_kind)
            .expect_err("expected CLI arguments to fail")
    }

    fn parse_err(arguments: &[&str]) -> clap::Error {
        parse_err_with_stdin(arguments, StdinKind::Terminal)
    }

    #[test]
    fn clap_command_definition_is_valid() {
        RawArgs::command().debug_assert();
    }

    #[test]
    fn minimal_capture_leaves_unspecified_config_fields_as_none() {
        let options = parse_capture(&["-o", "out.png", "--", "ls"]);

        assert_eq!(
            options.output,
            OutputTargets {
                file: Some(FileOutput {
                    path: PathBuf::from("out.png"),
                    format: OutputFormat::Png,
                }),
                clipboard: false,
            }
        );
        assert_eq!(
            options.source,
            CaptureSource::Command(CommandInvocation::Direct {
                program: String::from("ls"),
                arguments: Vec::new(),
            })
        );
        assert_eq!(options.timeout, None);
        assert_eq!(options.clipboard_timeout, None);
        assert_eq!(options.ignore_exit_code, None);
        assert_eq!(options.rows, None);
        assert_eq!(options.columns, None);
        assert_eq!(options.prompt, None);
        assert_eq!(options.title, None);
        assert_eq!(options.window_theme, None);
        assert_eq!(options.window_mode, None);
        assert_eq!(options.theme, None);
        assert_eq!(options.background, None);
        assert_eq!(options.padding_pixels, None);
        assert_eq!(options.show_shadow, None);
        assert_eq!(options.font, None);
        assert_eq!(options.font_size_pixels, None);
        assert_eq!(options.scale_factor, None);
        assert_eq!(options.outline_text, None);
        assert!(!options.json_output);
        assert_eq!(options.config_source, ConfigSource::Default);
    }

    #[test]
    fn output_targets_support_file_clipboard_or_both() {
        let clipboard_only = parse_capture(&["--clipboard", "--", "git", "status"]);
        assert_eq!(
            clipboard_only.output,
            OutputTargets {
                file: None,
                clipboard: true,
            }
        );

        let both = parse_capture(&["-o", "build.SVG", "-c", "--", "cargo", "test"]);
        assert_eq!(
            both.output,
            OutputTargets {
                file: Some(FileOutput {
                    path: PathBuf::from("build.SVG"),
                    format: OutputFormat::Svg,
                }),
                clipboard: true,
            }
        );

        let uppercase_png = parse_capture(&["--output", "SHOT.PNG", "--", "echo", "hi"]);
        assert_eq!(
            uppercase_png.output.file.expect("file output").format,
            OutputFormat::Png
        );

        let overridden = parse_capture(&["-o", "image.out", "--format", "svg", "--", "ls"]);
        assert_eq!(
            overridden.output.file.expect("file output").format,
            OutputFormat::Svg
        );

        let missing_output = parse_err(&["--", "ls"]);
        assert_eq!(missing_output.kind(), ErrorKind::MissingRequiredArgument);

        let unknown_extension = parse_err(&["-o", "image.webp", "--", "ls"]);
        assert_eq!(unknown_extension.kind(), ErrorKind::ValueValidation);

        let format_without_output = parse_err(&["-c", "--format", "png", "--", "ls"]);
        assert_eq!(
            format_without_output.kind(),
            ErrorKind::MissingRequiredArgument
        );

        let clipboard_with_timeout =
            parse_capture(&["-c", "--clipboard-timeout", "90s", "--", "ls"]);
        assert_eq!(
            clipboard_with_timeout.clipboard_timeout,
            Some(TimeoutSetting::Limited(Duration::from_secs(90)))
        );

        let clipboard_disabled_timeout =
            parse_capture(&["-c", "--clipboard-timeout", "0", "--", "ls"]);
        assert_eq!(
            clipboard_disabled_timeout.clipboard_timeout,
            Some(TimeoutSetting::Disabled)
        );

        let timeout_without_clipboard =
            parse_err(&["-o", "a.png", "--clipboard-timeout", "90s", "--", "ls"]);
        assert_eq!(
            timeout_without_clipboard.kind(),
            ErrorKind::MissingRequiredArgument
        );

        let invalid_clipboard_timeout = parse_err(&["-c", "--clipboard-timeout", "90", "--", "ls"]);
        assert_eq!(invalid_clipboard_timeout.kind(), ErrorKind::ValueValidation);
    }

    #[test]
    fn trailing_command_handles_with_and_without_double_dash() {
        let with_separator = parse_capture(&["-o", "a.png", "--", "ls", "-la"]);
        let without_separator = parse_capture(&["-o", "a.png", "ls", "-la"]);
        assert_eq!(with_separator.source, without_separator.source);
        assert_eq!(
            without_separator.source,
            CaptureSource::Command(CommandInvocation::Direct {
                program: String::from("ls"),
                arguments: vec![String::from("-la")],
            })
        );

        let colliding_flag = parse_capture(&["-o", "a.png", "ls", "--output", "foo"]);
        assert_eq!(
            colliding_flag.source,
            CaptureSource::Command(CommandInvocation::Direct {
                program: String::from("ls"),
                arguments: vec![String::from("--output"), String::from("foo")],
            })
        );

        let leading_hyphen_with_separator = parse_capture(&["-o", "a.png", "--", "-echo"]);
        assert_eq!(
            leading_hyphen_with_separator.source,
            CaptureSource::Command(CommandInvocation::Direct {
                program: String::from("-echo"),
                arguments: Vec::new(),
            })
        );

        let unknown_snaptty_flag = parse_err(&["-o", "a.png", "--unknown", "ls"]);
        assert_eq!(unknown_snaptty_flag.kind(), ErrorKind::UnknownArgument);

        let missing_command = parse_err(&["-o", "a.png"]);
        assert_eq!(missing_command.kind(), ErrorKind::MissingRequiredArgument);

        let empty_program = parse_err(&["-o", "a.png", "--", "   "]);
        assert_eq!(empty_program.kind(), ErrorKind::ValueValidation);
    }

    #[test]
    fn shell_flag_supports_default_and_equals_override() {
        let default_shell = parse_capture(&["-o", "a.png", "--shell", "--", "echo hi | cat"]);
        assert_eq!(
            default_shell.source,
            CaptureSource::Command(CommandInvocation::Shell {
                shell: ShellProgram::Default,
                command: String::from("echo hi | cat"),
            })
        );

        let shell_without_separator = parse_capture(&["-o", "a.png", "--shell", "ls"]);
        assert_eq!(
            shell_without_separator.source,
            CaptureSource::Command(CommandInvocation::Shell {
                shell: ShellProgram::Default,
                command: String::from("ls"),
            })
        );

        let custom_shell = parse_capture(&["-o", "a.png", "--shell=/bin/zsh", "--", "echo hi"]);
        assert_eq!(
            custom_shell.source,
            CaptureSource::Command(CommandInvocation::Shell {
                shell: ShellProgram::Custom(PathBuf::from("/bin/zsh")),
                command: String::from("echo hi"),
            })
        );

        let multiple_tokens_without_separator = parse_err(&["-o", "a.png", "--shell", "ls", "-la"]);
        assert_eq!(
            multiple_tokens_without_separator.kind(),
            ErrorKind::TooManyValues
        );

        let multiple_tokens_with_separator = parse_err(&[
            "-o",
            "a.png",
            "--shell",
            "--",
            "grep",
            "one two three",
            "file.txt",
        ]);
        assert_eq!(
            multiple_tokens_with_separator.kind(),
            ErrorKind::TooManyValues
        );

        let empty_shell_command = parse_err(&["-o", "a.png", "--shell", "--", "   "]);
        assert_eq!(empty_shell_command.kind(), ErrorKind::ValueValidation);

        let empty_shell = parse_err(&["-o", "a.png", "--shell=", "--", "ls"]);
        assert_eq!(empty_shell.kind(), ErrorKind::InvalidValue);
    }

    #[test]
    fn sizing_flags_enforce_bounds_and_conflicts() {
        let fixed = parse_capture(&["-o", "a.png", "--rows", "24", "--columns", "80", "--", "ls"]);
        assert_eq!(
            fixed.rows,
            Some(DimensionConstraint::Fixed(NonZeroU16::new(24).expect("24")))
        );
        assert_eq!(
            fixed.columns,
            Some(DimensionConstraint::Fixed(NonZeroU16::new(80).expect("80")))
        );

        let bounded = parse_capture(&[
            "-o",
            "a.png",
            "--max-rows",
            "40",
            "--max-columns",
            "100",
            "--",
            "ls",
        ]);
        assert_eq!(
            bounded.rows,
            Some(DimensionConstraint::Max(NonZeroU16::new(40).expect("40")))
        );
        assert_eq!(
            bounded.columns,
            Some(DimensionConstraint::Max(NonZeroU16::new(100).expect("100")))
        );

        assert_eq!(
            parse_err(&[
                "-o",
                "a.png",
                "--rows",
                "20",
                "--max-rows",
                "40",
                "--",
                "ls"
            ])
            .kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&[
                "-o",
                "a.png",
                "--columns",
                "80",
                "--max-columns",
                "100",
                "--",
                "ls"
            ])
            .kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--rows", "0", "--", "ls"]).kind(),
            ErrorKind::ValueValidation
        );
    }

    #[test]
    fn prompt_and_title_flags_support_bidirectional_overrides_and_conflicts() {
        let explicit = parse_capture(&["-o", "a.png", "--prompt=> ", "--title=Build", "--", "ls"]);
        assert_eq!(
            explicit.prompt,
            Some(PromptOverride::ExplicitPrefix(String::from("> ")))
        );
        assert_eq!(
            explicit.title,
            Some(TitleOverride::Explicit(String::from("Build")))
        );

        let empty_prompt = parse_capture(&["-o", "a.png", "--prompt=", "--", "ls"]);
        assert_eq!(
            empty_prompt.prompt,
            Some(PromptOverride::ExplicitPrefix(String::new()))
        );

        let default_prompt_and_auto_title =
            parse_capture(&["-o", "a.png", "--prompt", "--title", "ls", "-la"]);
        assert_eq!(
            default_prompt_and_auto_title.prompt,
            Some(PromptOverride::DefaultPrefix)
        );
        assert_eq!(
            default_prompt_and_auto_title.title,
            Some(TitleOverride::Auto)
        );
        assert_eq!(
            default_prompt_and_auto_title.source,
            CaptureSource::Command(CommandInvocation::Direct {
                program: String::from("ls"),
                arguments: vec![String::from("-la")],
            })
        );

        let hidden = parse_capture(&["-o", "a.png", "--no-prompt", "--no-title", "--", "ls"]);
        assert_eq!(hidden.prompt, Some(PromptOverride::Hidden));
        assert_eq!(hidden.title, Some(TitleOverride::Hidden));

        assert_eq!(
            parse_err(&["-o", "a.png", "--prompt", "--no-prompt", "--", "ls"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--prompt=> ", "--no-prompt", "--", "ls"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--title", "--no-title", "--", "ls"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--title=Hi", "--no-title", "--", "ls"]).kind(),
            ErrorKind::ArgumentConflict
        );
    }

    #[test]
    fn styling_and_execution_flags_validate_values_and_toggles() {
        let styled = parse_capture(&[
            "-o",
            "a.png",
            "--window-theme",
            "macos",
            "--window-mode",
            "dark",
            "--theme",
            "catppuccin-mocha",
            "--background",
            "linear-gradient(135deg, #667eea, #764ba2)",
            "--padding",
            "0",
            "--no-shadow",
            "--font",
            "JetBrains Mono",
            "--font-size",
            "16",
            "--scale",
            "2",
            "--ignore-exit-code",
            "--",
            "ls",
        ]);

        assert_eq!(styled.window_theme, Some(WindowTheme::Macos));
        assert_eq!(styled.window_mode, Some(WindowMode::Dark));
        assert_eq!(styled.theme, Some(String::from("catppuccin-mocha")));
        assert_eq!(
            styled.background,
            Some(
                "linear-gradient(135deg, #667eea, #764ba2)"
                    .parse::<BackgroundSpec>()
                    .expect("valid gradient")
            )
        );
        assert_eq!(styled.padding_pixels, Some(0));
        assert_eq!(styled.show_shadow, Some(false));
        assert_eq!(styled.font, Some(String::from("JetBrains Mono")));
        assert_eq!(styled.font_size_pixels, NonZeroU16::new(16));
        assert_eq!(styled.scale_factor, NonZeroU8::new(2));
        assert_eq!(styled.ignore_exit_code, Some(true));

        let overrides = parse_capture(&[
            "-o",
            "a.png",
            "--no-background",
            "--shadow",
            "--no-ignore-exit-code",
            "--",
            "ls",
        ]);
        assert_eq!(overrides.background, Some(BackgroundSpec::Transparent));
        assert_eq!(overrides.show_shadow, Some(true));
        assert_eq!(overrides.ignore_exit_code, Some(false));

        assert_eq!(
            parse_err(&[
                "-o",
                "a.png",
                "--background",
                "#000000",
                "--no-background",
                "--",
                "ls"
            ])
            .kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--shadow", "--no-shadow", "--", "ls"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&[
                "-o",
                "a.png",
                "--ignore-exit-code",
                "--no-ignore-exit-code",
                "--",
                "ls"
            ])
            .kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--theme", "", "--", "ls"]).kind(),
            ErrorKind::ValueValidation
        );
        assert_eq!(
            parse_err(&["-o", "a.png", "--font", "  ", "--", "ls"]).kind(),
            ErrorKind::ValueValidation
        );

        for invalid_number in ["0", "-1", "1.5", "abc"] {
            assert_eq!(
                parse_err(&["-o", "a.png", "--font-size", invalid_number, "--", "ls"]).kind(),
                ErrorKind::ValueValidation
            );
            assert_eq!(
                parse_err(&["-o", "a.png", "--scale", invalid_number, "--", "ls"]).kind(),
                ErrorKind::ValueValidation
            );
        }
    }

    #[test]
    fn background_spec_parser_accepts_valid_and_rejects_invalid_specs() {
        use crate::background::{GradientDirection, GradientStop, LinearGradientSpec, RgbaColor};

        assert_eq!(
            "TRANSPARENT"
                .parse::<BackgroundSpec>()
                .expect("transparent"),
            BackgroundSpec::Transparent
        );
        assert_eq!(
            "#abc".parse::<BackgroundSpec>().expect("short hex"),
            BackgroundSpec::Solid(RgbaColor::new(0xaa, 0xbb, 0xcc, 0xff))
        );
        assert_eq!(
            "#abc8".parse::<BackgroundSpec>().expect("short hexa"),
            BackgroundSpec::Solid(RgbaColor::new(0xaa, 0xbb, 0xcc, 0x88))
        );
        assert_eq!(
            "#1e1e2e".parse::<BackgroundSpec>().expect("hex"),
            BackgroundSpec::Solid(RgbaColor::new(0x1e, 0x1e, 0x2e, 0xff))
        );
        assert_eq!(
            "#1e1e2eff".parse::<BackgroundSpec>().expect("hexa"),
            BackgroundSpec::Solid(RgbaColor::new(0x1e, 0x1e, 0x2e, 0xff))
        );
        assert_eq!(
            "LINEAR-GRADIENT(to right, #000, #fff)"
                .parse::<BackgroundSpec>()
                .expect("gradient"),
            BackgroundSpec::LinearGradient(
                LinearGradientSpec::new(
                    GradientDirection::ToRight,
                    vec![
                        GradientStop {
                            color: RgbaColor::new(0, 0, 0, 0xff),
                            position: None,
                        },
                        GradientStop {
                            color: RgbaColor::new(0xff, 0xff, 0xff, 0xff),
                            position: None,
                        },
                    ],
                )
                .expect("valid gradient")
            )
        );

        for invalid in [
            "",
            "#12",
            "#12345",
            "#zzzzzz",
            "linear-gradient()",
            "linear-gradient(135deg, #fff)",
            "linear-gradient(45px, #000, #fff)",
            "red",
        ] {
            assert!(
                invalid.parse::<BackgroundSpec>().is_err(),
                "expected `{invalid}` to fail"
            );
            assert_eq!(
                parse_err(&["-o", "a.png", "--background", invalid, "--", "ls"]).kind(),
                ErrorKind::ValueValidation
            );
        }
    }

    #[test]
    fn timeout_parser_accepts_valid_durations_and_rejects_invalid_ones() {
        assert_eq!(
            "0".parse::<TimeoutSetting>().expect("zero"),
            TimeoutSetting::Disabled
        );
        assert_eq!(
            "0s".parse::<TimeoutSetting>().expect("zero seconds"),
            TimeoutSetting::Disabled
        );
        assert_eq!(
            "0ms".parse::<TimeoutSetting>().expect("zero millis"),
            TimeoutSetting::Disabled
        );
        assert_eq!(
            "500ms".parse::<TimeoutSetting>().expect("millis"),
            TimeoutSetting::Limited(Duration::from_millis(500))
        );
        assert_eq!(
            "30s".parse::<TimeoutSetting>().expect("seconds"),
            TimeoutSetting::Limited(Duration::from_secs(30))
        );
        assert_eq!(
            "2m".parse::<TimeoutSetting>().expect("minutes"),
            TimeoutSetting::Limited(Duration::from_secs(120))
        );
        assert_eq!(
            "1h".parse::<TimeoutSetting>().expect("hours"),
            TimeoutSetting::Limited(Duration::from_secs(3600))
        );
        assert_eq!(
            "1m30s".parse::<TimeoutSetting>().expect("compound"),
            TimeoutSetting::Limited(Duration::from_secs(90))
        );
        assert_eq!(
            "1.5s".parse::<TimeoutSetting>().expect("fractional"),
            TimeoutSetting::Limited(Duration::from_millis(1500))
        );

        for invalid in ["", "30", "-5s", "5x", "99999999999999999999h"] {
            assert!(
                invalid.parse::<TimeoutSetting>().is_err(),
                "expected `{invalid}` to fail"
            );
        }
    }

    #[test]
    fn config_and_discovery_flags_handle_exclusivity_and_conflicts() {
        let custom_config = parse_capture(&["-o", "a.png", "--config", "custom.toml", "--", "ls"]);
        assert_eq!(
            custom_config.config_source,
            ConfigSource::File(PathBuf::from("custom.toml"))
        );

        let no_config = parse_capture(&["-o", "a.png", "--no-config", "--", "ls"]);
        assert_eq!(no_config.config_source, ConfigSource::Disabled);

        assert_eq!(
            parse_err(&[
                "-o",
                "a.png",
                "--config",
                "custom.toml",
                "--no-config",
                "--",
                "ls"
            ])
            .kind(),
            ErrorKind::ArgumentConflict
        );

        assert_eq!(
            try_parse_from(["snaptty", "--list-themes"]).expect("list themes"),
            Action::ListThemes { json: false }
        );
        assert_eq!(
            try_parse_from(["snaptty", "--list-themes", "--json"]).expect("list themes json"),
            Action::ListThemes { json: true }
        );
        assert_eq!(
            try_parse_from(["snaptty", "--list-window-themes"]).expect("list window themes"),
            Action::ListWindowThemes { json: false }
        );
        assert_eq!(
            try_parse_from(["snaptty", "--list-window-themes", "--json"])
                .expect("list window themes json"),
            Action::ListWindowThemes { json: true }
        );

        assert_eq!(
            parse_err(&["--list-themes", "--list-window-themes"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["--list-themes", "-o", "a.png"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["--list-themes", "--", "ls"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["--list-themes", "--no-config"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["--list-window-themes", "--theme", "nord"]).kind(),
            ErrorKind::ArgumentConflict
        );
    }

    #[test]
    fn outline_text_json_and_completions_flags_parse_and_validate() {
        let outlined_and_json =
            parse_capture(&["-o", "a.svg", "--outline-text", "--json", "--", "ls"]);
        assert_eq!(outlined_and_json.outline_text, Some(true));
        assert!(outlined_and_json.json_output);

        let no_outline = parse_capture(&["-o", "a.svg", "--no-outline-text", "--", "ls"]);
        assert_eq!(no_outline.outline_text, Some(false));
        assert!(!no_outline.json_output);

        assert_eq!(
            parse_err(&[
                "-o",
                "a.svg",
                "--outline-text",
                "--no-outline-text",
                "--",
                "ls"
            ])
            .kind(),
            ErrorKind::ArgumentConflict
        );

        let stdin_json = parse_capture_with_stdin(&["-o", "a.png", "--json"], StdinKind::Piped);
        assert_eq!(stdin_json.source, CaptureSource::Stdin);
        assert!(stdin_json.json_output);

        for (flag_value, expected) in [
            ("bash", CompletionShell::Bash),
            ("zsh", CompletionShell::Zsh),
            ("fish", CompletionShell::Fish),
            ("powershell", CompletionShell::Powershell),
        ] {
            assert_eq!(
                try_parse_from(["snaptty", "--completions", flag_value]).expect("completions"),
                Action::Completions(expected)
            );
            let script_bytes = generate_completions(expected);
            let script =
                String::from_utf8(script_bytes).expect("completion script should be valid UTF-8");
            assert_ne!(script.trim(), "");
            assert!(script.contains("snaptty"));
            assert!(script.contains("outline-text"));
            assert!(script.contains("clipboard-timeout"));
            assert!(script.contains("json"));
            assert!(script.contains("completions"));
        }

        assert_eq!(
            parse_err(&["--completions", "bash", "--json"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["--completions", "bash", "--list-themes"]).kind(),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            parse_err(&["--completions", "tcsh"]).kind(),
            ErrorKind::InvalidValue
        );
    }

    #[test]
    fn stdin_pipe_mode_auto_detects_piped_input_and_rejects_command_only_flags() {
        let basic = parse_capture_with_stdin(&["-o", "piped.png"], StdinKind::Piped);
        assert_eq!(basic.source, CaptureSource::Stdin);

        let clipboard_stdin =
            parse_capture_with_stdin(&["-c", "--clipboard-timeout", "45s"], StdinKind::Piped);
        assert_eq!(clipboard_stdin.source, CaptureSource::Stdin);
        assert_eq!(
            clipboard_stdin.clipboard_timeout,
            Some(TimeoutSetting::Limited(Duration::from_secs(45)))
        );

        let configured = parse_capture_with_stdin(
            &[
                "-o",
                "piped.png",
                "--no-prompt",
                "--timeout",
                "5s",
                "--title=Logs",
                "--rows",
                "10",
                "--columns",
                "80",
            ],
            StdinKind::Piped,
        );
        assert_eq!(configured.source, CaptureSource::Stdin);
        assert_eq!(configured.prompt, Some(PromptOverride::Hidden));
        assert_eq!(
            configured.timeout,
            Some(TimeoutSetting::Limited(Duration::from_secs(5)))
        );
        assert_eq!(
            configured.title,
            Some(TitleOverride::Explicit(String::from("Logs")))
        );

        let command_with_piped_stdin = parse_capture_with_stdin(
            &[
                "-o",
                "cmd.png",
                "--prompt=> ",
                "--shell",
                "--ignore-exit-code",
                "--",
                "echo hi",
            ],
            StdinKind::Piped,
        );
        assert_eq!(
            command_with_piped_stdin.source,
            CaptureSource::Command(CommandInvocation::Shell {
                shell: ShellProgram::Default,
                command: String::from("echo hi"),
            })
        );

        for rejected in [
            vec!["-o", "a.png", "--shell"],
            vec!["-o", "a.png", "--shell=/bin/sh"],
            vec!["-o", "a.png", "--prompt"],
            vec!["-o", "a.png", "--prompt=> "],
            vec!["-o", "a.png", "--ignore-exit-code"],
            vec!["-o", "a.png", "--no-ignore-exit-code"],
        ] {
            let error = parse_err_with_stdin(&rejected, StdinKind::Piped);
            assert_eq!(
                error.kind(),
                ErrorKind::ArgumentConflict,
                "expected conflict for {rejected:?}, got {error}"
            );
        }

        let terminal_missing = parse_err_with_stdin(&["-o", "a.png"], StdinKind::Terminal);
        assert_eq!(terminal_missing.kind(), ErrorKind::MissingRequiredArgument);

        assert_eq!(
            try_parse_from_with_stdin(["snaptty", "--list-themes"], StdinKind::Piped)
                .expect("list themes"),
            Action::ListThemes { json: false }
        );
        assert_eq!(
            try_parse_from_with_stdin(["snaptty", "--list-window-themes"], StdinKind::Piped)
                .expect("list window themes"),
            Action::ListWindowThemes { json: false }
        );
    }
}
