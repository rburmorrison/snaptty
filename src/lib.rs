/// Outer canvas background parsing, gradient geometry, and canvas layout.
pub mod background;
/// Command-line interface parsing and validation.
pub mod cli;
/// Configuration file loading, bootstrapping, and precedence merging.
pub mod config;
/// Pure SVG builder, bundled font loading, and `resvg` PNG rasterization.
pub mod render;
/// Cross-platform pseudo-terminal command execution.
pub mod runner;
/// Pure VT100/ANSI screen extraction, sizing, and prompt/title layout.
pub mod terminal;
/// Kitty color theme parsing, discovery, and luminance resolution.
pub mod theme;
/// Window chrome geometry and color resolution.
pub mod window;

use std::fs;
use std::io::{self, Write as _};
use std::process::ExitCode;

use anyhow::Context as _;
use cli::{Action, OutputFormat};

/// Runs the `snaptty` CLI entrypoint and returns the process exit code.
///
/// # Errors
///
/// Returns an error if configuration loading, theme loading, window chrome resolution, font
/// loading, command execution, or rendering/writing output fails.
pub fn run() -> anyhow::Result<ExitCode> {
    let action = cli::parse();

    match action {
        Action::Capture(options) => run_capture(*options),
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

fn run_capture(options: cli::CaptureOptions) -> anyhow::Result<ExitCode> {
    let file_config = config::load_config(&options.config_source)?;
    let resolved = config::resolve_config(options, file_config);

    if resolved.output.clipboard {
        anyhow::bail!("Clipboard output (`--clipboard`) is not implemented yet");
    }

    let loaded_theme = theme::load_theme(&resolved.styling.theme)?;
    let window_chrome = window::resolve_window_chrome(
        resolved.styling.window_theme,
        resolved.styling.window_mode,
        &loaded_theme.palette,
    )?;
    let canvas_style = background::resolve_canvas_style(
        &resolved.styling.background,
        resolved.styling.padding_pixels,
        resolved.styling.show_shadow,
        &window_chrome,
    );
    let loaded_fonts = render::load_font_database(&resolved.styling.font)?;

    let runner_config = runner::RunnerConfig::from(&resolved);
    let capture = runner::execute(&runner_config)?;

    let document = terminal::extract_screen(&capture.bytes, &resolved);
    let metrics = render::CellMetrics::from_font_size_pixels(resolved.styling.font_size_pixels);
    let rendered_svg = render::build_svg(
        &document,
        &loaded_theme.palette,
        &window_chrome,
        &canvas_style,
        metrics,
        &loaded_fonts.font_stack,
    );

    if let Some(file_output) = &resolved.output.file {
        let output_bytes = match file_output.format {
            OutputFormat::Svg => rendered_svg.xml.into_bytes(),
            OutputFormat::Png => {
                render::rasterize_png(&rendered_svg, &loaded_fonts, resolved.styling.scale_factor)?
            }
        };

        if let Some(parent) = file_output
            .path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create output directory `{}`", parent.display())
            })?;
        }

        fs::write(&file_output.path, output_bytes).with_context(|| {
            format!(
                "Failed to write rendered screenshot to `{}`",
                file_output.path.display()
            )
        })?;
    }

    let exit_code = capture
        .exit_status
        .process_exit_code(resolved.execution.ignore_exit_code);
    Ok(ExitCode::from(exit_code))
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
