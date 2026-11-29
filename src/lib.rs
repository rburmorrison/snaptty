//! `snaptty` is a cross-platform CLI tool that runs commands in a real pseudo-terminal
//! (or reads piped stdin) and renders styled PNG and SVG screenshots.
//!
//! Install the CLI with `cargo install snaptty` and see the
//! [repository README](https://github.com/rburmorrison/snaptty) for usage and examples.
//!
//! This library target exists to support the `snaptty` binary, integration tests, and
//! workspace tooling; its internal modules are hidden and are not a stable public API.

#[doc(hidden)]
pub mod background;
#[doc(hidden)]
pub mod cli;
#[doc(hidden)]
pub mod clipboard;
#[doc(hidden)]
pub mod config;
#[doc(hidden)]
pub mod render;
#[doc(hidden)]
pub mod runner;
#[doc(hidden)]
pub mod terminal;
#[doc(hidden)]
pub mod theme;
#[doc(hidden)]
pub mod window;

use std::fs;
use std::io::{self, IsTerminal as _, Write as _};
use std::process::ExitCode;

use anyhow::Context as _;
use cli::{Action, OutputFormat};

/// Runs the `snaptty` CLI entrypoint and returns the process exit code.
///
/// # Errors
///
/// Returns an error if configuration loading, theme loading, window chrome resolution, font
/// loading, command execution, or rendering/writing output fails.
#[doc(hidden)]
pub fn run() -> anyhow::Result<ExitCode> {
    let action = cli::parse();

    match action {
        Action::Capture(options) => run_capture(*options),
        Action::ListThemes => {
            let use_color = io::stdout().is_terminal()
                && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
            let style = if use_color {
                theme::ThemeListStyle::AnsiColor
            } else {
                theme::ThemeListStyle::Plain
            };
            let listing = theme::format_theme_list_with_style(&theme::list_themes(), style);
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

    let clipboard_backend = if resolved.output.clipboard {
        Some(clipboard::resolve_system_backend()?)
    } else {
        None
    };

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
    let prepared_font = render::prepare_font(&resolved.styling.font)?;

    let (raw_bytes, exit_code) = capture_input(&resolved, &loaded_theme.palette)?;

    let document = terminal::extract_screen(&raw_bytes, &resolved);
    let metrics = render::CellMetrics::from_font_size_pixels(resolved.styling.font_size_pixels);
    let rendered_svg = render::build_svg(
        &document,
        &loaded_theme.palette,
        &window_chrome,
        &canvas_style,
        metrics,
        prepared_font.font_stack(),
    );

    let needs_png = clipboard_backend.is_some()
        || resolved
            .output
            .file
            .as_ref()
            .is_some_and(|file| file.format == OutputFormat::Png);
    let pixel_output = if matches!(
        clipboard_backend,
        Some(clipboard::ClipboardBackend::WindowsNative)
    ) {
        render::PixelOutput::PngAndStraightRgba
    } else {
        render::PixelOutput::PngOnly
    };
    let rasterized = if needs_png {
        let needs_fallback = render::document_needs_system_font_fallback(&document);
        let loaded_fonts = prepared_font.into_loaded_fonts(needs_fallback);
        Some(render::rasterize_image(
            &rendered_svg,
            &loaded_fonts,
            resolved.styling.scale_factor,
            pixel_output,
        )?)
    } else {
        None
    };

    if let Some(file_output) = &resolved.output.file {
        let output_bytes = match file_output.format {
            OutputFormat::Svg => rendered_svg.xml.as_bytes(),
            OutputFormat::Png => rasterized
                .as_ref()
                .context("Internal error: PNG output requested without rasterized image")?
                .png_bytes
                .as_slice(),
        };

        write_output_file(&file_output.path, output_bytes)?;
    }

    if let Some(backend) = &clipboard_backend {
        let image = rasterized
            .as_ref()
            .context("Internal error: clipboard output requested without rasterized image")?;
        let clipboard_image = clipboard::ClipboardImage {
            png_bytes: &image.png_bytes,
            width_pixels: image.width_pixels,
            height_pixels: image.height_pixels,
            straight_rgba_bytes: image.straight_rgba_bytes.as_deref(),
        };
        clipboard::copy_image(backend, &clipboard_image)?;
    }

    Ok(ExitCode::from(exit_code))
}

fn capture_input(
    resolved: &config::ResolvedConfig,
    palette: &theme::ColorTheme,
) -> anyhow::Result<(Vec<u8>, u8)> {
    match &resolved.execution.source {
        cli::CaptureSource::Command(command) => {
            let runner_config = runner::RunnerConfig::new(
                command.clone(),
                runner::PtyDimensions::from(&resolved.sizing),
                resolved.execution.timeout,
            )
            .with_terminal_colors(runner::TerminalQueryColors {
                foreground: palette.foreground,
                background: palette.background,
            });
            let capture = runner::execute(&runner_config)?;
            let exit_code = capture
                .exit_status
                .process_exit_code(resolved.execution.ignore_exit_code);
            Ok((capture.bytes, exit_code))
        }
        cli::CaptureSource::Stdin => {
            let bytes = runner::capture_stdin(
                resolved.execution.timeout,
                runner::DEFAULT_MAX_CAPTURE_BYTES,
            )?;
            Ok((bytes, 0))
        }
    }
}

fn write_output_file(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create output directory `{}`", parent.display()))?;
    }

    fs::write(path, bytes).with_context(|| {
        format!(
            "Failed to write rendered screenshot to `{}`",
            path.display()
        )
    })?;

    Ok(())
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
