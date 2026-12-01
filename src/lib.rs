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
pub mod metadata;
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
        Action::ListThemes { json } => {
            if json {
                let payload = metadata::build_theme_list_metadata(&theme::list_themes());
                let json_output = metadata::format_json(&payload)?;
                write_stdout(json_output.as_bytes(), "theme list JSON")?;
            } else {
                let style = if stdout_supports_ansi_color() {
                    theme::ThemeListStyle::AnsiColor
                } else {
                    theme::ThemeListStyle::Plain
                };
                let listing = theme::format_theme_list_with_style(&theme::list_themes(), style);
                write_stdout(listing.as_bytes(), "theme list")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Action::ListWindowThemes { json } => {
            if json {
                let payload = metadata::build_window_theme_list_metadata(&window::WINDOW_THEMES);
                let json_output = metadata::format_json(&payload)?;
                write_stdout(json_output.as_bytes(), "window theme list JSON")?;
            } else {
                let style = if stdout_supports_ansi_color() {
                    window::WindowThemeListStyle::AnsiColor
                } else {
                    window::WindowThemeListStyle::Plain
                };
                let listing = window::format_window_theme_list_with_style(style);
                write_stdout(listing.as_bytes(), "window theme list")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        Action::Completions(shell) => {
            let script = cli::generate_completions(shell);
            write_stdout(&script, "shell completions")?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn stdout_supports_ansi_color() -> bool {
    io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
}

struct CapturedInput {
    bytes: Vec<u8>,
    outcome: metadata::CaptureOutcome,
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
    let resolved_font_family = prepared_font.font_stack().primary_family().to_owned();

    let captured = capture_input(&resolved, &loaded_theme.palette)?;

    let document = terminal::extract_screen(&captured.bytes, &resolved);
    let metrics = render::CellMetrics::from_font_size_pixels(resolved.styling.font_size_pixels);
    let rendered_svg = render::build_svg(
        &document,
        &loaded_theme.palette,
        &window_chrome,
        &canvas_style,
        metrics,
        prepared_font.font_stack(),
    );

    let (rasterized, outlined_svg) = render_outputs(
        &resolved,
        &document,
        &rendered_svg,
        prepared_font,
        clipboard_backend.as_ref(),
    )?;

    let written_file_bytes = deliver_outputs(
        &resolved.output,
        clipboard_backend.as_ref(),
        resolved.clipboard_timeout,
        &rendered_svg,
        outlined_svg.as_deref(),
        rasterized.as_ref(),
    )?;

    if resolved.json_output {
        let capture_metadata = metadata::build_capture_metadata(metadata::CaptureMetadataInput {
            resolved: &resolved,
            document: &document,
            svg: &rendered_svg,
            rasterized: rasterized.as_ref(),
            written_file_bytes,
            outlined_svg_text: outlined_svg.is_some(),
            resolved_theme_name: &loaded_theme.name,
            resolved_window_mode: window_chrome.mode,
            resolved_font_family: &resolved_font_family,
            outcome: &captured.outcome,
        });
        let json_output = metadata::format_json(&capture_metadata)?;
        write_stdout(json_output.as_bytes(), "capture metadata JSON")?;
    }

    Ok(ExitCode::from(captured.outcome.process_exit_code()))
}

fn render_outputs(
    resolved: &config::ResolvedConfig,
    document: &terminal::TerminalDocument,
    rendered_svg: &render::RenderedSvg,
    prepared_font: render::PreparedFont,
    clipboard_backend: Option<&clipboard::ClipboardBackend>,
) -> anyhow::Result<(Option<render::RasterizedImage>, Option<String>)> {
    let needs_png = clipboard_backend.is_some()
        || resolved
            .output
            .file
            .as_ref()
            .is_some_and(|file| file.format == OutputFormat::Png);
    let needs_svg_outline = resolved.styling.outline_text
        && resolved
            .output
            .file
            .as_ref()
            .is_some_and(|file| file.format == OutputFormat::Svg);
    let loaded_fonts = if needs_png || needs_svg_outline {
        let needs_fallback = render::document_needs_system_font_fallback(document);
        Some(prepared_font.into_loaded_fonts(needs_fallback))
    } else {
        None
    };

    let pixel_output = if matches!(
        clipboard_backend,
        Some(clipboard::ClipboardBackend::WindowsNative)
    ) {
        render::PixelOutput::PngAndStraightRgba
    } else {
        render::PixelOutput::PngOnly
    };
    let rasterized = if needs_png {
        let fonts = loaded_fonts
            .as_ref()
            .context("Internal error: PNG output requested without loaded fonts")?;
        Some(render::rasterize_image(
            rendered_svg,
            fonts,
            resolved.styling.scale_factor,
            pixel_output,
        )?)
    } else {
        None
    };

    let outlined_svg = if needs_svg_outline {
        let fonts = loaded_fonts
            .as_ref()
            .context("Internal error: SVG outlining requested without loaded fonts")?;
        Some(render::outline_svg_text(rendered_svg, fonts)?)
    } else {
        None
    };

    Ok((rasterized, outlined_svg))
}

fn deliver_outputs(
    output_targets: &cli::OutputTargets,
    clipboard_backend: Option<&clipboard::ClipboardBackend>,
    clipboard_timeout: cli::TimeoutSetting,
    rendered_svg: &render::RenderedSvg,
    outlined_svg: Option<&str>,
    rasterized: Option<&render::RasterizedImage>,
) -> anyhow::Result<Option<usize>> {
    let written_file_bytes = if let Some(file_output) = &output_targets.file {
        let output_bytes = match file_output.format {
            OutputFormat::Svg => {
                outlined_svg.map_or_else(|| rendered_svg.xml.as_bytes(), str::as_bytes)
            }
            OutputFormat::Png => rasterized
                .context("Internal error: PNG output requested without rasterized image")?
                .png_bytes
                .as_slice(),
        };

        write_output_file(&file_output.path, output_bytes)?;
        Some(output_bytes.len())
    } else {
        None
    };

    if let Some(backend) = clipboard_backend {
        let image = rasterized
            .context("Internal error: clipboard output requested without rasterized image")?;
        let clipboard_image = clipboard::ClipboardImage {
            png_bytes: &image.png_bytes,
            width_pixels: image.width_pixels,
            height_pixels: image.height_pixels,
            straight_rgba_bytes: image.straight_rgba_bytes.as_deref(),
        };
        clipboard::copy_image(backend, &clipboard_image, clipboard_timeout)?;
    }

    Ok(written_file_bytes)
}

fn capture_input(
    resolved: &config::ResolvedConfig,
    palette: &theme::ColorTheme,
) -> anyhow::Result<CapturedInput> {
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
            let process_exit_code = capture
                .exit_status
                .process_exit_code(resolved.execution.ignore_exit_code);
            Ok(CapturedInput {
                bytes: capture.bytes,
                outcome: metadata::CaptureOutcome::Command {
                    exit_status: capture.exit_status,
                    process_exit_code,
                },
            })
        }
        cli::CaptureSource::Stdin => {
            let bytes = runner::capture_stdin(
                resolved.execution.timeout,
                runner::DEFAULT_MAX_CAPTURE_BYTES,
            )?;
            Ok(CapturedInput {
                bytes,
                outcome: metadata::CaptureOutcome::Stdin,
            })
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
