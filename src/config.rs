//! Configuration file loading, bootstrapping, and precedence merging.

mod io;
mod types;

use std::num::NonZeroU16;

use anyhow::Context as _;

pub use io::{default_config_dir, default_config_path, load_config};
pub use types::{
    DEFAULT_CLIPBOARD_TIMEOUT, DEFAULT_FONT, DEFAULT_FONT_SIZE_PIXELS, DEFAULT_IGNORE_EXIT_CODE,
    DEFAULT_MAX_COLUMNS, DEFAULT_MAX_ROWS, DEFAULT_OUTLINE_TEXT, DEFAULT_PADDING_PIXELS,
    DEFAULT_PROMPT, DEFAULT_SCALE_FACTOR, DEFAULT_SHOW_PROMPT, DEFAULT_SHOW_SHADOW,
    DEFAULT_SHOW_TITLE, DEFAULT_THEME, DEFAULT_TIMEOUT, DEFAULT_WINDOW_MODE, DEFAULT_WINDOW_THEME,
    ExecutionConfig, FileConfig, PromptDisplay, ResolvedConfig, SizingConfig, StylingConfig,
    TitleDisplay,
};

use crate::cli::{
    BackgroundSpec, CaptureOptions, CaptureSource, DimensionConstraint, PromptOverride,
    TitleOverride,
};

/// Commented `config.toml` template written on first run showing every supported default.
pub const DEFAULT_CONFIG_TEMPLATE: &str = include_str!("../resources/config/default_config.toml");

/// Parses a `config.toml` document and validates string fields shared with the CLI.
///
/// # Errors
///
/// Returns an error if the TOML syntax is invalid, unknown keys are present, or any field value
/// fails validation.
pub fn parse_config_toml(contents: &str) -> anyhow::Result<FileConfig> {
    let config: FileConfig =
        toml::from_str(contents).context("Failed to parse configuration TOML")?;

    ensure_non_empty_setting(config.theme.as_deref(), "theme")?;
    ensure_non_empty_setting(config.font.as_deref(), "font")?;

    Ok(config)
}

fn ensure_non_empty_setting(value: Option<&str>, key_name: &str) -> anyhow::Result<()> {
    if let Some(text) = value
        && text.trim().is_empty()
    {
        anyhow::bail!("Configuration option `{key_name}` cannot be empty");
    }

    Ok(())
}

/// Merges built-in defaults, `config.toml` settings, and CLI overrides into [`ResolvedConfig`].
#[must_use]
pub fn resolve_config(options: CaptureOptions, file: FileConfig) -> ResolvedConfig {
    let execution = ExecutionConfig {
        source: options.source,
        timeout: options.timeout.or(file.timeout).unwrap_or(DEFAULT_TIMEOUT),
        ignore_exit_code: options
            .ignore_exit_code
            .or(file.ignore_exit_code)
            .unwrap_or(DEFAULT_IGNORE_EXIT_CODE),
    };

    let sizing = SizingConfig {
        rows: resolve_dimension(options.rows, file.max_rows, DEFAULT_MAX_ROWS),
        columns: resolve_dimension(options.columns, file.max_columns, DEFAULT_MAX_COLUMNS),
    };

    let prompt = match execution.source {
        CaptureSource::Stdin => PromptDisplay::Hidden,
        CaptureSource::Command(_) => resolve_prompt(options.prompt, file.show_prompt, file.prompt),
    };
    let title = resolve_title(options.title, file.show_title);

    let styling = StylingConfig {
        window_theme: options
            .window_theme
            .or(file.window_theme)
            .unwrap_or(DEFAULT_WINDOW_THEME),
        window_mode: options
            .window_mode
            .or(file.window_mode)
            .unwrap_or(DEFAULT_WINDOW_MODE),
        theme: options
            .theme
            .or(file.theme)
            .unwrap_or_else(|| String::from(DEFAULT_THEME)),
        background: options
            .background
            .or(file.background)
            .unwrap_or(BackgroundSpec::Transparent),
        padding_pixels: options
            .padding_pixels
            .or(file.padding)
            .unwrap_or(DEFAULT_PADDING_PIXELS),
        show_shadow: options
            .show_shadow
            .or(file.shadow)
            .unwrap_or(DEFAULT_SHOW_SHADOW),
        font: options
            .font
            .or(file.font)
            .unwrap_or_else(|| String::from(DEFAULT_FONT)),
        font_size_pixels: options
            .font_size_pixels
            .or(file.font_size)
            .unwrap_or(DEFAULT_FONT_SIZE_PIXELS),
        scale_factor: options
            .scale_factor
            .or(file.scale)
            .unwrap_or(DEFAULT_SCALE_FACTOR),
        outline_text: options
            .outline_text
            .or(file.outline_text)
            .unwrap_or(DEFAULT_OUTLINE_TEXT),
    };

    ResolvedConfig {
        output: options.output,
        execution,
        sizing,
        prompt,
        title,
        styling,
        json_output: options.json_output,
        clipboard_timeout: options
            .clipboard_timeout
            .or(file.clipboard_timeout)
            .unwrap_or(DEFAULT_CLIPBOARD_TIMEOUT),
    }
}

const fn resolve_dimension(
    cli_override: Option<DimensionConstraint>,
    file_max: Option<NonZeroU16>,
    default_max: NonZeroU16,
) -> DimensionConstraint {
    match cli_override {
        Some(constraint) => constraint,
        None => match file_max {
            Some(max) => DimensionConstraint::Max(max),
            None => DimensionConstraint::Max(default_max),
        },
    }
}

fn resolve_prompt(
    cli_override: Option<PromptOverride>,
    file_show_prompt: Option<bool>,
    file_prompt: Option<String>,
) -> PromptDisplay {
    let configured_prefix = file_prompt.unwrap_or_else(|| String::from(DEFAULT_PROMPT));

    match cli_override {
        Some(PromptOverride::Hidden) => PromptDisplay::Hidden,
        Some(PromptOverride::DefaultPrefix) => PromptDisplay::Shown {
            prefix: configured_prefix,
        },
        Some(PromptOverride::ExplicitPrefix(prefix)) => PromptDisplay::Shown { prefix },
        None => {
            if file_show_prompt.unwrap_or(DEFAULT_SHOW_PROMPT) {
                PromptDisplay::Shown {
                    prefix: configured_prefix,
                }
            } else {
                PromptDisplay::Hidden
            }
        }
    }
}

fn resolve_title(
    cli_override: Option<TitleOverride>,
    file_show_title: Option<bool>,
) -> TitleDisplay {
    match cli_override {
        Some(TitleOverride::Hidden) => TitleDisplay::Hidden,
        Some(TitleOverride::Auto) => TitleDisplay::Auto,
        Some(TitleOverride::Explicit(text)) => TitleDisplay::Explicit(text),
        None => {
            if file_show_title.unwrap_or(DEFAULT_SHOW_TITLE) {
                TitleDisplay::Auto
            } else {
                TitleDisplay::Hidden
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU8, NonZeroU16};
    use std::path::PathBuf;
    use std::time::Duration;

    use indoc::indoc;

    use super::*;
    use crate::cli::{
        Action, CaptureSource, CommandInvocation, ConfigSource, FileOutput, OutputFormat,
        OutputTargets, StdinKind, TimeoutSetting, WindowMode, WindowTheme, try_parse_from,
        try_parse_from_with_stdin,
    };

    fn minimal_cli_options() -> CaptureOptions {
        let action =
            try_parse_from(["snaptty", "-o", "out.png", "--", "ls"]).expect("minimal CLI parses");
        match action {
            Action::Capture(options) => *options,
            Action::ListThemes { .. }
            | Action::ListWindowThemes { .. }
            | Action::Completions(_) => {
                panic!("expected Capture action")
            }
        }
    }

    #[test]
    fn defaults_apply_when_file_and_cli_are_empty() {
        let resolved = resolve_config(minimal_cli_options(), FileConfig::default());

        assert_eq!(
            resolved.output,
            OutputTargets {
                file: Some(FileOutput {
                    path: PathBuf::from("out.png"),
                    format: OutputFormat::Png,
                }),
                clipboard: false,
            }
        );
        assert_eq!(
            resolved.execution,
            ExecutionConfig {
                source: CaptureSource::Command(CommandInvocation::Direct {
                    program: String::from("ls"),
                    arguments: Vec::new(),
                }),
                timeout: TimeoutSetting::Limited(Duration::from_secs(30)),
                ignore_exit_code: false,
            }
        );
        assert_eq!(
            resolved.sizing,
            SizingConfig {
                rows: DimensionConstraint::Max(NonZeroU16::new(40).expect("40")),
                columns: DimensionConstraint::Max(NonZeroU16::new(100).expect("100")),
            }
        );
        assert_eq!(
            resolved.prompt,
            PromptDisplay::Shown {
                prefix: String::from("$ "),
            }
        );
        assert_eq!(resolved.title, TitleDisplay::Auto);
        assert_eq!(
            resolved.styling,
            StylingConfig {
                window_theme: WindowTheme::Generic,
                window_mode: WindowMode::Auto,
                theme: String::from("default-dark"),
                background: BackgroundSpec::Transparent,
                padding_pixels: 24,
                show_shadow: true,
                font: String::from("JetBrains Mono"),
                font_size_pixels: NonZeroU16::new(14).expect("14"),
                scale_factor: NonZeroU8::new(2).expect("2"),
                outline_text: false,
            }
        );
        assert!(!resolved.json_output);
        assert_eq!(
            resolved.clipboard_timeout,
            TimeoutSetting::Limited(Duration::from_secs(60))
        );
    }

    #[test]
    fn parses_full_valid_config_toml() {
        let toml_text = indoc! {r##"
            theme = "tokyo-night"
            window_theme = "macos"
            window_mode = "dark"
            max_rows = 50
            max_columns = 120
            prompt = "❯ "
            show_prompt = false
            show_title = false
            font = "Fira Code"
            font_size = 16
            scale = 3
            background = "#1a1b26"
            padding = 32
            shadow = false
            outline_text = true
            timeout = "45s"
            clipboard_timeout = "90s"
            ignore_exit_code = true
        "##};

        let parsed = parse_config_toml(toml_text).expect("valid full config");

        assert_eq!(parsed.theme.as_deref(), Some("tokyo-night"));
        assert_eq!(parsed.window_theme, Some(WindowTheme::Macos));
        assert_eq!(parsed.window_mode, Some(WindowMode::Dark));
        assert_eq!(parsed.max_rows, NonZeroU16::new(50));
        assert_eq!(parsed.max_columns, NonZeroU16::new(120));
        assert_eq!(parsed.prompt.as_deref(), Some("❯ "));
        assert_eq!(parsed.show_prompt, Some(false));
        assert_eq!(parsed.show_title, Some(false));
        assert_eq!(parsed.font.as_deref(), Some("Fira Code"));
        assert_eq!(parsed.font_size, NonZeroU16::new(16));
        assert_eq!(parsed.scale, NonZeroU8::new(3));
        assert_eq!(
            parsed.background,
            Some(BackgroundSpec::Solid(crate::background::RgbaColor::new(
                0x1a, 0x1b, 0x26, 0xff
            )))
        );
        assert_eq!(parsed.padding, Some(32));
        assert_eq!(parsed.shadow, Some(false));
        assert_eq!(parsed.outline_text, Some(true));
        assert_eq!(
            parsed.timeout,
            Some(TimeoutSetting::Limited(Duration::from_secs(45)))
        );
        assert_eq!(
            parsed.clipboard_timeout,
            Some(TimeoutSetting::Limited(Duration::from_secs(90)))
        );
        assert_eq!(parsed.ignore_exit_code, Some(true));
    }

    #[test]
    fn rejects_unknown_fields_and_invalid_values() {
        for invalid in [
            "unknown_key = true",
            "rows = 24",
            "columns = 80",
            "show_command = true",
            "theme = \"\"",
            "theme = \"   \"",
            "font = \"\"",
            "font = \"  \"",
            "timeout = \"30\"",
            "clipboard_timeout = \"60\"",
            "clipboard_timeout = \"\"",
            "background = \"red\"",
            "background = \"linear-gradient(#000)\"",
            "background = \"linear-gradient(45px, #000, #fff)\"",
            "max_rows = 0",
            "max_columns = 0",
            "font_size = 0",
            "scale = 0",
            "window_theme = \"beos\"",
            "window_mode = \"dim\"",
        ] {
            assert!(
                parse_config_toml(invalid).is_err(),
                "expected `{invalid}` to be rejected"
            );
        }
    }

    fn parse_capture_cli(arguments: &[&str]) -> CaptureOptions {
        let mut full_args = vec!["snaptty"];
        full_args.extend_from_slice(arguments);

        match try_parse_from(full_args).expect("cli parse") {
            Action::Capture(options) => *options,
            Action::ListThemes { .. }
            | Action::ListWindowThemes { .. }
            | Action::Completions(_) => panic!("expected Capture"),
        }
    }

    #[test]
    fn precedence_merges_config_and_cli_overrides() {
        let file = parse_config_toml(indoc! {r#"
            theme = "nord"
            window_theme = "linux"
            window_mode = "light"
            max_rows = 55
            max_columns = 110
            prompt = "❯ "
            show_prompt = false
            show_title = false
            font = "Iosevka"
            font_size = 15
            scale = 3
            background = "linear-gradient(to right, #000, #fff)"
            padding = 12
            shadow = false
            outline_text = true
            timeout = "10s"
            clipboard_timeout = "2m"
            ignore_exit_code = true
        "#})
        .expect("valid file config");

        let cli_overrides = parse_capture_cli(&[
            "-o",
            "out.svg",
            "--rows",
            "20",
            "--columns",
            "80",
            "--prompt",
            "--title",
            "--shadow",
            "--no-outline-text",
            "--json",
            "--no-ignore-exit-code",
            "--",
            "git",
            "status",
        ]);

        let resolved = resolve_config(cli_overrides, file);
        assert_eq!(
            resolved.sizing.rows,
            DimensionConstraint::Fixed(NonZeroU16::new(20).expect("20"))
        );
        assert_eq!(
            resolved.sizing.columns,
            DimensionConstraint::Fixed(NonZeroU16::new(80).expect("80"))
        );
        assert_eq!(
            resolved.prompt,
            PromptDisplay::Shown {
                prefix: String::from("❯ "),
            }
        );
        assert_eq!(resolved.title, TitleDisplay::Auto);
        assert!(resolved.styling.show_shadow);
        assert!(!resolved.styling.outline_text);
        assert!(resolved.json_output);
        assert!(!resolved.execution.ignore_exit_code);
        assert_eq!(resolved.styling.theme, "nord");
        assert_eq!(resolved.styling.window_theme, WindowTheme::Linux);
        assert_eq!(resolved.styling.window_mode, WindowMode::Light);
        assert_eq!(resolved.styling.font, "Iosevka");
        assert_eq!(resolved.styling.font_size_pixels.get(), 15);
        assert_eq!(resolved.styling.scale_factor.get(), 3);
        assert_eq!(resolved.styling.padding_pixels, 12);
        assert_eq!(
            resolved.execution.timeout,
            TimeoutSetting::Limited(Duration::from_secs(10))
        );
        assert_eq!(
            resolved.clipboard_timeout,
            TimeoutSetting::Limited(Duration::from_secs(120))
        );
    }

    #[test]
    fn prompt_and_title_precedence_overrides_config_defaults() {
        let disabled_file =
            parse_config_toml("prompt = \"❯ \"\nshow_prompt = false\nshow_title = false\n")
                .expect("disabled file config");
        let explicit = parse_capture_cli(&[
            "-o",
            "out.png",
            "--prompt=> ",
            "--title=Custom Title",
            "--",
            "ls",
        ]);
        let resolved_explicit = resolve_config(explicit, disabled_file);
        assert_eq!(
            resolved_explicit.prompt,
            PromptDisplay::Shown {
                prefix: String::from("> "),
            }
        );
        assert_eq!(
            resolved_explicit.title,
            TitleDisplay::Explicit(String::from("Custom Title"))
        );

        let enabled_file = parse_config_toml("show_prompt = true\nshow_title = true\n")
            .expect("enabled file config");
        let empty_prompt =
            parse_capture_cli(&["-o", "out.png", "--prompt=", "--no-title", "--", "ls"]);
        let resolved_empty = resolve_config(empty_prompt, enabled_file.clone());
        assert_eq!(
            resolved_empty.prompt,
            PromptDisplay::Shown {
                prefix: String::new(),
            }
        );
        assert_eq!(resolved_empty.title, TitleDisplay::Hidden);

        let mut hidden_cli = parse_capture_cli(&[
            "-o",
            "out.png",
            "--no-background",
            "--no-prompt",
            "--no-shadow",
            "--ignore-exit-code",
            "--",
            "ls",
        ]);
        hidden_cli.config_source = ConfigSource::Disabled;
        let resolved_hidden = resolve_config(hidden_cli, enabled_file);
        assert_eq!(
            resolved_hidden.styling.background,
            BackgroundSpec::Transparent
        );
        assert_eq!(resolved_hidden.prompt, PromptDisplay::Hidden);
        assert!(!resolved_hidden.styling.show_shadow);
        assert!(resolved_hidden.execution.ignore_exit_code);
    }

    #[test]
    fn no_background_cli_flag_overrides_configured_background() {
        let configured =
            parse_config_toml("background = \"linear-gradient(135deg, #111, #222)\"\n")
                .expect("configured background parses");
        let cli_override = parse_capture_cli(&["-o", "out.png", "--no-background", "--", "ls"]);

        let resolved = resolve_config(cli_override, configured);
        assert_eq!(resolved.styling.background, BackgroundSpec::Transparent);
    }

    #[test]
    fn default_config_template_round_trips_to_identical_defaults() {
        let uncommented: String = DEFAULT_CONFIG_TEMPLATE
            .lines()
            .filter_map(|line| {
                let candidate = line.strip_prefix("# ")?;
                candidate.contains('=').then_some(candidate)
            })
            .collect::<Vec<_>>()
            .join("\n");

        let parsed = parse_config_toml(&uncommented).expect("uncommented template should parse");

        assert!(parsed.theme.is_some());
        assert!(parsed.window_theme.is_some());
        assert!(parsed.window_mode.is_some());
        assert!(parsed.max_rows.is_some());
        assert!(parsed.max_columns.is_some());
        assert!(parsed.prompt.is_some());
        assert!(parsed.show_prompt.is_some());
        assert!(parsed.show_title.is_some());
        assert!(parsed.font.is_some());
        assert!(parsed.font_size.is_some());
        assert!(parsed.scale.is_some());
        assert!(parsed.background.is_some());
        assert!(parsed.padding.is_some());
        assert!(parsed.shadow.is_some());
        assert!(parsed.outline_text.is_some());
        assert!(parsed.timeout.is_some());
        assert!(parsed.clipboard_timeout.is_some());
        assert!(parsed.ignore_exit_code.is_some());

        assert_eq!(
            resolve_config(minimal_cli_options(), parsed),
            resolve_config(minimal_cli_options(), FileConfig::default())
        );
    }

    #[test]
    fn stdin_mode_hides_prompt_and_preserves_timeout_and_title_precedence() {
        let stdin_cli = |arguments: &[&str]| {
            let mut full_args = vec!["snaptty"];
            full_args.extend_from_slice(arguments);
            match try_parse_from_with_stdin(full_args, StdinKind::Piped).expect("stdin cli parse") {
                Action::Capture(options) => *options,
                Action::ListThemes { .. }
                | Action::ListWindowThemes { .. }
                | Action::Completions(_) => panic!("expected Capture"),
            }
        };

        let file = parse_config_toml(indoc! {r#"
            prompt = "❯ "
            show_prompt = true
            show_title = true
            timeout = "12s"
            ignore_exit_code = true
        "#})
        .expect("valid file config");

        let default_title = resolve_config(stdin_cli(&["-o", "out.png"]), file.clone());
        assert_eq!(default_title.execution.source, CaptureSource::Stdin);
        assert_eq!(default_title.prompt, PromptDisplay::Hidden);
        assert_eq!(default_title.title, TitleDisplay::Auto);
        assert_eq!(
            default_title.execution.timeout,
            TimeoutSetting::Limited(Duration::from_secs(12))
        );

        let cli_overrides = resolve_config(
            stdin_cli(&["-o", "out.png", "--timeout", "0", "--title=Piped Output"]),
            file,
        );
        assert_eq!(cli_overrides.prompt, PromptDisplay::Hidden);
        assert_eq!(
            cli_overrides.title,
            TitleDisplay::Explicit(String::from("Piped Output"))
        );
        assert_eq!(cli_overrides.execution.timeout, TimeoutSetting::Disabled);

        let hidden_title = resolve_config(
            stdin_cli(&["-o", "out.png", "--no-title"]),
            FileConfig::default(),
        );
        assert_eq!(hidden_title.prompt, PromptDisplay::Hidden);
        assert_eq!(hidden_title.title, TitleDisplay::Hidden);
        assert_eq!(
            hidden_title.execution.timeout,
            TimeoutSetting::Limited(Duration::from_secs(30))
        );
    }

    #[test]
    fn clipboard_timeout_zero_disables_timeout() {
        let parsed = parse_config_toml("clipboard_timeout = \"0\"\n").expect("valid zero timeout");
        assert_eq!(parsed.clipboard_timeout, Some(TimeoutSetting::Disabled));

        let resolved = resolve_config(minimal_cli_options(), parsed);
        assert_eq!(resolved.clipboard_timeout, TimeoutSetting::Disabled);

        let file_with_timeout =
            parse_config_toml("clipboard_timeout = \"90s\"\n").expect("valid file timeout");
        let cli_duration = parse_capture_cli(&["-c", "--clipboard-timeout", "30s", "--", "ls"]);
        let resolved_override = resolve_config(cli_duration, file_with_timeout.clone());
        assert_eq!(
            resolved_override.clipboard_timeout,
            TimeoutSetting::Limited(Duration::from_secs(30))
        );

        let cli_disabled = parse_capture_cli(&["-c", "--clipboard-timeout", "0", "--", "ls"]);
        let resolved_disabled = resolve_config(cli_disabled, file_with_timeout);
        assert_eq!(
            resolved_disabled.clipboard_timeout,
            TimeoutSetting::Disabled
        );
    }
}
