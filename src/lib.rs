/// Outer canvas background parsing, gradient geometry, and canvas layout.
pub mod background;
/// Command-line interface parsing and validation.
pub mod cli;
/// Configuration file loading, bootstrapping, and precedence merging.
pub mod config;
/// Cross-platform pseudo-terminal command execution.
pub mod runner;
/// Kitty color theme parsing, discovery, and luminance resolution.
pub mod theme;
/// Window chrome geometry and color resolution.
pub mod window;

use std::io::{self, Write as _};
use std::process::ExitCode;

use anyhow::Context as _;
use cli::Action;

/// Runs the `snaptty` CLI entrypoint and returns the process exit code.
///
/// # Errors
///
/// Returns an error if configuration loading, theme loading, window chrome resolution, command
/// execution, or writing output fails.
pub fn run() -> anyhow::Result<ExitCode> {
    let action = cli::parse();

    match action {
        Action::Capture(options) => {
            let file_config = config::load_config(&options.config_source)?;
            let resolved = config::resolve_config(*options, file_config);
            let loaded_theme = theme::load_theme(&resolved.styling.theme)?;
            let window_chrome = window::resolve_window_chrome(
                resolved.styling.window_theme,
                resolved.styling.window_mode,
                &loaded_theme.palette,
            )?;
            let _canvas_style = background::resolve_canvas_style(
                &resolved.styling.background,
                resolved.styling.padding_pixels,
                resolved.styling.show_shadow,
                &window_chrome,
            );

            let runner_config = runner::RunnerConfig::from(&resolved);
            let capture = runner::execute(&runner_config)?;

            write_stdout(&capture.bytes, "captured command output")?;

            let exit_code = capture
                .exit_status
                .process_exit_code(resolved.execution.ignore_exit_code);
            Ok(ExitCode::from(exit_code))
        }
        Action::ListThemes => {
            let listing = theme::format_theme_list(&theme::list_themes());
            write_stdout(listing.as_bytes(), "theme list")?;
            Ok(ExitCode::SUCCESS)
        }
        Action::ListWindowThemes => {
            let listing = window::format_window_theme_list();
            write_stdout(listing.as_bytes(), "window theme list")?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn write_stdout(bytes: &[u8], output_label: &str) -> anyhow::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(bytes)
        .with_context(|| format!("Failed to write {output_label} to stdout"))?;
    stdout
        .flush()
        .with_context(|| format!("Failed to flush {output_label} to stdout"))?;

    Ok(())
}
