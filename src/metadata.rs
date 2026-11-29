//! Pure structured JSON metadata builders for `--json` output.

use serde::Serialize;

use crate::cli::{OutputFormat, WindowTheme};
use crate::config::ResolvedConfig;
use crate::render::{RasterizedImage, RenderedSvg};
use crate::runner::ChildExitStatus;
use crate::terminal::TerminalDocument;
use crate::theme::{
    DiscoveredTheme, ResolvedWindowMode, RgbColor, ThemePreviewColors, ThemeSource,
    ordered_themes_for_listing,
};
use crate::window::WindowThemeInfo;

/// Outcome of acquiring terminal bytes from either a child command or piped standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// Captured from a spawned child command inside a pseudo-terminal.
    Command {
        /// Raw exit status reported by the child process.
        exit_status: ChildExitStatus,
        /// Effective exit code `snaptty` should return after applying `--ignore-exit-code`.
        process_exit_code: u8,
    },
    /// Captured from piped standard input.
    Stdin,
}

impl CaptureOutcome {
    /// Returns the process exit code `snaptty` should return for this capture.
    #[must_use]
    pub const fn process_exit_code(&self) -> u8 {
        match self {
            Self::Command {
                process_exit_code, ..
            } => *process_exit_code,
            Self::Stdin => 0,
        }
    }
}

/// Pure inputs needed to construct [`CaptureMetadata`].
#[derive(Debug, Clone, Copy)]
pub struct CaptureMetadataInput<'a> {
    /// Fully resolved CLI and `config.toml` settings.
    pub resolved: &'a ResolvedConfig,
    /// Sized and truncated terminal document.
    pub document: &'a TerminalDocument,
    /// Generated SVG document with logical canvas dimensions.
    pub svg: &'a RenderedSvg,
    /// Rasterized PNG image when PNG or clipboard output was generated.
    pub rasterized: Option<&'a RasterizedImage>,
    /// Byte length written to the output file when `--output` was requested.
    pub written_file_bytes: Option<usize>,
    /// Whether SVG text outlining was applied to the written SVG output.
    pub outlined_svg_text: bool,
    /// Resolved color theme name.
    pub resolved_theme_name: &'a str,
    /// Resolved light/dark window chrome mode.
    pub resolved_window_mode: ResolvedWindowMode,
    /// Resolved primary font family name.
    pub resolved_font_family: &'a str,
    /// Capture source outcome (command exit status or stdin).
    pub outcome: &'a CaptureOutcome,
}

/// Top-level JSON metadata emitted on `stdout` for a `--json` capture run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CaptureMetadata {
    /// Destination targets written by the capture.
    pub output: OutputMetadata,
    /// Logical and physical output dimensions.
    pub dimensions: DimensionsMetadata,
    /// Extracted terminal grid dimensions, truncation, and title.
    pub terminal: TerminalMetadata,
    /// Resolved theme, window chrome, and typography settings.
    pub style: StyleMetadata,
    /// Input source and child exit status details.
    pub capture: CaptureExecutionMetadata,
}

/// File and clipboard output summary inside [`CaptureMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputMetadata {
    /// Written file details, or `null` for `--clipboard`-only runs.
    pub file: Option<FileOutputMetadata>,
    /// Whether the rendered PNG image was copied to the clipboard.
    pub clipboard: bool,
}

/// Written output file details inside [`OutputMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileOutputMetadata {
    /// Destination path passed to `--output`.
    pub path: String,
    /// Rendered file format (`"png"` or `"svg"`).
    pub format: OutputFormat,
    /// File size in bytes.
    pub bytes: usize,
    /// Whether `<text>` elements were outlined into vector paths.
    pub outlined_text: bool,
}

/// Logical and physical canvas dimensions inside [`CaptureMetadata`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DimensionsMetadata {
    /// Outer canvas width in logical pixels.
    pub logical_width: f64,
    /// Outer canvas height in logical pixels.
    pub logical_height: f64,
    /// Rasterized PNG width in physical pixels (`null` on SVG-only runs).
    pub pixel_width: Option<u32>,
    /// Rasterized PNG height in physical pixels (`null` on SVG-only runs).
    pub pixel_height: Option<u32>,
    /// Rasterization scale factor (`null` on SVG-only runs).
    pub scale: Option<u8>,
}

/// Terminal viewport geometry and title metadata inside [`CaptureMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TerminalMetadata {
    /// Rendered terminal column width.
    pub columns: u16,
    /// Number of rendered command output rows.
    pub output_rows: usize,
    /// Number of rendered synthetic command prompt rows.
    pub prompt_rows: usize,
    /// Total rendered terminal rows (prompt + output + optional truncation footer).
    pub total_rows: usize,
    /// Number of omitted output rows below the truncation limit.
    pub truncated_rows: usize,
    /// Resolved window title, or `null` when hidden or unset.
    pub title: Option<String>,
}

/// Resolved styling metadata inside [`CaptureMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StyleMetadata {
    /// Resolved color theme name.
    pub theme: String,
    /// Selected window chrome theme.
    pub window_theme: WindowTheme,
    /// Resolved light or dark window chrome variant.
    pub window_mode: ResolvedWindowMode,
    /// Resolved primary font family name.
    pub font: String,
    /// Terminal font size in logical pixels.
    pub font_size: u16,
}

/// Input source kind reported in [`CaptureExecutionMetadata`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureSourceKind {
    /// Output captured from executing a command in a PTY.
    Command,
    /// Output read from piped standard input.
    Stdin,
}

/// Execution source and exit-code accounting inside [`CaptureMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaptureExecutionMetadata {
    /// Whether input came from a command or piped stdin.
    pub source: CaptureSourceKind,
    /// Child exit code, or `null` for stdin mode or signal termination.
    pub exit_code: Option<u32>,
    /// Terminating signal name if killed by a signal.
    pub signal: Option<String>,
    /// Whether `--ignore-exit-code` suppressed a non-zero child status.
    pub ignored_exit_code: bool,
    /// Exit code returned by `snaptty`.
    pub process_exit_code: u8,
}

/// Top-level JSON response for `--list-themes --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeListMetadata {
    /// Discovered Kitty color themes in canonical listing order.
    pub themes: Vec<ThemeListEntryMetadata>,
}

/// Discovery source classification inside [`ThemeListEntryMetadata`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeSourceKind {
    /// Explicit `.conf` file path.
    DirectFile,
    /// Theme file in the user's `snaptty` themes directory.
    SnapttyDir,
    /// Theme file in the user's Kitty themes directory.
    KittyDir,
    /// Theme inside Kitty's local `kitty-themes.zip` cache archive.
    KittyCache,
    /// Built-in `snaptty` theme compiled into the binary.
    Bundled,
    /// Verified Kitty theme inside the bundled `kitty-themes.zip` archive.
    BundledKitty,
}

/// Palette preview hex strings inside [`ThemeListEntryMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemePreviewMetadata {
    /// Terminal background hex color (`#rrggbb`).
    pub background: String,
    /// Terminal foreground hex color (`#rrggbb`).
    pub foreground: String,
    /// First six chromatic ANSI palette entries (`color1`–`color6`).
    pub accents: [String; 6],
}

/// Single theme entry inside [`ThemeListMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeListEntryMetadata {
    /// Theme name used with `--theme <NAME>`.
    pub name: String,
    /// Discovery origin category.
    pub source: ThemeSourceKind,
    /// Backing file or archive path when discovered on disk.
    pub path: Option<String>,
    /// Natural light or dark classification.
    pub mode: Option<ResolvedWindowMode>,
    /// Theme author or maintainer attribution.
    pub author: Option<String>,
    /// Theme license identifier or notice.
    pub license: Option<String>,
    /// Compact color preview hex strings.
    pub preview: Option<ThemePreviewMetadata>,
}

/// Top-level JSON response for `--list-window-themes --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WindowThemeListMetadata {
    /// Built-in window chrome themes.
    pub window_themes: Vec<WindowThemeEntryMetadata>,
}

/// Single window theme entry inside [`WindowThemeListMetadata`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WindowThemeEntryMetadata {
    /// CLI window theme name.
    pub name: &'static str,
    /// Short human-readable summary of the chrome style.
    pub description: &'static str,
    /// Whether rendering support is implemented.
    pub available: bool,
}

/// Builds structured [`CaptureMetadata`] from pure capture results.
#[must_use]
pub fn build_capture_metadata(input: CaptureMetadataInput<'_>) -> CaptureMetadata {
    let file = input.resolved.output.file.as_ref().map(|file_output| {
        let outlined_text = file_output.format == OutputFormat::Svg && input.outlined_svg_text;
        FileOutputMetadata {
            path: file_output.path.display().to_string(),
            format: file_output.format,
            bytes: input.written_file_bytes.unwrap_or(0),
            outlined_text,
        }
    });

    let (pixel_width, pixel_height, scale) = input.rasterized.map_or((None, None, None), |image| {
        (
            Some(image.width_pixels),
            Some(image.height_pixels),
            Some(input.resolved.styling.scale_factor.get()),
        )
    });

    let capture = match input.outcome {
        CaptureOutcome::Command {
            exit_status,
            process_exit_code,
        } => {
            let exit_code = if exit_status.signal.is_some() {
                None
            } else {
                Some(exit_status.exit_code)
            };
            CaptureExecutionMetadata {
                source: CaptureSourceKind::Command,
                exit_code,
                signal: exit_status.signal.clone(),
                ignored_exit_code: input.resolved.execution.ignore_exit_code,
                process_exit_code: *process_exit_code,
            }
        }
        CaptureOutcome::Stdin => CaptureExecutionMetadata {
            source: CaptureSourceKind::Stdin,
            exit_code: None,
            signal: None,
            ignored_exit_code: false,
            process_exit_code: 0,
        },
    };

    CaptureMetadata {
        output: OutputMetadata {
            file,
            clipboard: input.resolved.output.clipboard,
        },
        dimensions: DimensionsMetadata {
            logical_width: input.svg.width_pixels,
            logical_height: input.svg.height_pixels,
            pixel_width,
            pixel_height,
            scale,
        },
        terminal: TerminalMetadata {
            columns: input.document.columns,
            output_rows: input.document.output_rows.len(),
            prompt_rows: input.document.prompt_rows.len(),
            total_rows: input.document.total_rows(),
            truncated_rows: input.document.truncated_row_count,
            title: input.document.title.clone(),
        },
        style: StyleMetadata {
            theme: input.resolved_theme_name.to_owned(),
            window_theme: input.resolved.styling.window_theme,
            window_mode: input.resolved_window_mode,
            font: input.resolved_font_family.to_owned(),
            font_size: input.resolved.styling.font_size_pixels.get(),
        },
        capture,
    }
}

/// Builds structured [`ThemeListMetadata`] in canonical listing order.
#[must_use]
pub fn build_theme_list_metadata(themes: &[DiscoveredTheme]) -> ThemeListMetadata {
    let entries = ordered_themes_for_listing(themes)
        .into_iter()
        .map(|entry| {
            let (source, path) = classify_theme_source(&entry.source);
            ThemeListEntryMetadata {
                name: entry.name.clone(),
                source,
                path,
                mode: entry.metadata.mode,
                author: entry.metadata.author.clone(),
                license: entry.metadata.license.clone(),
                preview: entry.metadata.preview.map(preview_to_metadata),
            }
        })
        .collect();

    ThemeListMetadata { themes: entries }
}

/// Builds structured [`WindowThemeListMetadata`] from built-in window theme descriptors.
#[must_use]
pub fn build_window_theme_list_metadata(themes: &[WindowThemeInfo]) -> WindowThemeListMetadata {
    let window_themes = themes
        .iter()
        .map(|entry| WindowThemeEntryMetadata {
            name: entry.name,
            description: entry.description,
            available: entry.implemented,
        })
        .collect();

    WindowThemeListMetadata { window_themes }
}

/// Serializes `value` as compact single-line JSON terminated with a newline.
///
/// # Errors
///
/// Returns an error if `serde_json` fails to serialize `value`.
pub fn format_json<T: Serialize>(value: &T) -> anyhow::Result<String> {
    use anyhow::Context as _;

    let mut json = serde_json::to_string(value).context("Failed to serialize JSON output")?;
    json.push('\n');
    Ok(json)
}

fn classify_theme_source(source: &ThemeSource) -> (ThemeSourceKind, Option<String>) {
    match source {
        ThemeSource::DirectFile(path) => (
            ThemeSourceKind::DirectFile,
            Some(path.display().to_string()),
        ),
        ThemeSource::SnapttyDir(path) => (
            ThemeSourceKind::SnapttyDir,
            Some(path.display().to_string()),
        ),
        ThemeSource::KittyDir(path) => {
            (ThemeSourceKind::KittyDir, Some(path.display().to_string()))
        }
        ThemeSource::KittyCache(path) => (
            ThemeSourceKind::KittyCache,
            Some(path.display().to_string()),
        ),
        ThemeSource::Bundled => (ThemeSourceKind::Bundled, None),
        ThemeSource::BundledKitty => (ThemeSourceKind::BundledKitty, None),
    }
}

fn preview_to_metadata(preview: ThemePreviewColors) -> ThemePreviewMetadata {
    ThemePreviewMetadata {
        background: preview.background.to_hex(),
        foreground: preview.foreground.to_hex(),
        accents: preview.accents.map(RgbColor::to_hex),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;
    use crate::cli::{Action, StdinKind, try_parse_from_with_stdin};
    use crate::config::{FileConfig, resolve_config};
    use crate::render::PixelOutput;
    use crate::terminal::TerminalRow;
    use crate::theme::{ThemeMetadata, list_themes};
    use crate::window::WINDOW_THEMES;

    fn sample_resolved(args: &[&str], stdin_kind: StdinKind) -> ResolvedConfig {
        let mut command_line = vec!["snaptty"];
        command_line.extend_from_slice(args);
        let Action::Capture(options) =
            try_parse_from_with_stdin(command_line, stdin_kind).expect("CLI parses")
        else {
            panic!("expected capture action");
        };
        resolve_config(*options, FileConfig::default())
    }

    fn sample_document(title: Option<&str>, truncated_row_count: usize) -> TerminalDocument {
        TerminalDocument {
            columns: 64,
            prompt_rows: vec![TerminalRow::empty()],
            output_rows: vec![TerminalRow::empty(), TerminalRow::empty()],
            truncated_row_count,
            title: title.map(str::to_owned),
        }
    }

    fn sample_svg() -> RenderedSvg {
        RenderedSvg {
            xml: String::from("<svg/>"),
            width_pixels: 620.0,
            height_pixels: 340.0,
            raster_shadow_plan: None,
        }
    }

    fn sample_rasterized() -> RasterizedImage {
        RasterizedImage {
            png_bytes: vec![0; 128],
            width_pixels: 1240,
            height_pixels: 680,
            straight_rgba_bytes: None,
        }
    }

    #[test]
    fn formats_compact_single_line_json_for_png_capture() {
        let resolved = sample_resolved(
            &["-o", "example.png", "--json", "--", "git", "status"],
            StdinKind::Terminal,
        );
        let document = sample_document(Some("git status"), 0);
        let svg = sample_svg();
        let rasterized = sample_rasterized();
        let outcome = CaptureOutcome::Command {
            exit_status: ChildExitStatus {
                exit_code: 0,
                signal: None,
            },
            process_exit_code: 0,
        };

        let metadata = build_capture_metadata(CaptureMetadataInput {
            resolved: &resolved,
            document: &document,
            svg: &svg,
            rasterized: Some(&rasterized),
            written_file_bytes: Some(18_432),
            outlined_svg_text: false,
            resolved_theme_name: "default-dark",
            resolved_window_mode: ResolvedWindowMode::Dark,
            resolved_font_family: "JetBrains Mono",
            outcome: &outcome,
        });

        let formatted = format_json(&metadata).expect("serializes");
        assert!(formatted.ends_with('\n'));
        assert_eq!(formatted.lines().count(), 1);

        let parsed: Value = serde_json::from_str(&formatted).expect("valid JSON");
        assert_eq!(parsed["output"]["file"]["path"], "example.png");
        assert_eq!(parsed["output"]["file"]["format"], "png");
        assert_eq!(parsed["output"]["file"]["bytes"], 18_432);
        assert_eq!(parsed["output"]["file"]["outlined_text"], false);
        assert_eq!(parsed["output"]["clipboard"], false);
        assert_eq!(parsed["dimensions"]["logical_width"], 620.0);
        assert_eq!(parsed["dimensions"]["logical_height"], 340.0);
        assert_eq!(parsed["dimensions"]["pixel_width"], 1240);
        assert_eq!(parsed["dimensions"]["pixel_height"], 680);
        assert_eq!(parsed["dimensions"]["scale"], 2);
        assert_eq!(parsed["terminal"]["columns"], 64);
        assert_eq!(parsed["terminal"]["output_rows"], 2);
        assert_eq!(parsed["terminal"]["prompt_rows"], 1);
        assert_eq!(parsed["terminal"]["total_rows"], 3);
        assert_eq!(parsed["terminal"]["truncated_rows"], 0);
        assert_eq!(parsed["terminal"]["title"], "git status");
        assert_eq!(parsed["style"]["theme"], "default-dark");
        assert_eq!(parsed["style"]["window_theme"], "generic");
        assert_eq!(parsed["style"]["window_mode"], "dark");
        assert_eq!(parsed["style"]["font"], "JetBrains Mono");
        assert_eq!(parsed["style"]["font_size"], 14);
        assert_eq!(parsed["capture"]["source"], "command");
        assert_eq!(parsed["capture"]["exit_code"], 0);
        assert_eq!(parsed["capture"]["signal"], Value::Null);
        assert_eq!(parsed["capture"]["ignored_exit_code"], false);
        assert_eq!(parsed["capture"]["process_exit_code"], 0);
    }

    #[test]
    fn formats_svg_only_and_clipboard_only_variants() {
        let svg_resolved = sample_resolved(
            &["-o", "out.svg", "--outline-text", "--json", "--", "ls"],
            StdinKind::Terminal,
        );
        let document = sample_document(None, 5);
        let svg = sample_svg();
        let outcome = CaptureOutcome::Command {
            exit_status: ChildExitStatus {
                exit_code: 0,
                signal: None,
            },
            process_exit_code: 0,
        };

        let svg_meta = build_capture_metadata(CaptureMetadataInput {
            resolved: &svg_resolved,
            document: &document,
            svg: &svg,
            rasterized: None,
            written_file_bytes: Some(4096),
            outlined_svg_text: true,
            resolved_theme_name: "Tokyo Night",
            resolved_window_mode: ResolvedWindowMode::Dark,
            resolved_font_family: "JetBrains Mono",
            outcome: &outcome,
        });
        let svg_json: Value =
            serde_json::from_str(&format_json(&svg_meta).expect("serializes")).expect("JSON");
        assert_eq!(svg_json["output"]["file"]["format"], "svg");
        assert_eq!(svg_json["output"]["file"]["outlined_text"], true);
        assert_eq!(svg_json["dimensions"]["pixel_width"], Value::Null);
        assert_eq!(svg_json["dimensions"]["pixel_height"], Value::Null);
        assert_eq!(svg_json["dimensions"]["scale"], Value::Null);
        assert_eq!(svg_json["terminal"]["truncated_rows"], 5);
        assert_eq!(svg_json["terminal"]["total_rows"], 4);
        assert_eq!(svg_json["terminal"]["title"], Value::Null);

        let clip_resolved =
            sample_resolved(&["--clipboard", "--json", "--", "ls"], StdinKind::Terminal);
        let rasterized = sample_rasterized();
        let clip_meta = build_capture_metadata(CaptureMetadataInput {
            resolved: &clip_resolved,
            document: &document,
            svg: &svg,
            rasterized: Some(&rasterized),
            written_file_bytes: None,
            outlined_svg_text: false,
            resolved_theme_name: "default-light",
            resolved_window_mode: ResolvedWindowMode::Light,
            resolved_font_family: "JetBrains Mono",
            outcome: &outcome,
        });
        let clip_json: Value =
            serde_json::from_str(&format_json(&clip_meta).expect("serializes")).expect("JSON");
        assert_eq!(clip_json["output"]["file"], Value::Null);
        assert_eq!(clip_json["output"]["clipboard"], true);
        assert_eq!(clip_json["dimensions"]["pixel_width"], 1240);
        assert_eq!(clip_json["style"]["window_mode"], "light");
    }

    #[test]
    fn formats_nonzero_signal_and_stdin_outcomes() {
        let ignored = sample_resolved(
            &["-o", "a.png", "--ignore-exit-code", "--json", "--", "false"],
            StdinKind::Terminal,
        );
        let document = sample_document(Some("false"), 0);
        let svg = sample_svg();
        let rasterized = sample_rasterized();

        let ignored_meta = build_capture_metadata(CaptureMetadataInput {
            resolved: &ignored,
            document: &document,
            svg: &svg,
            rasterized: Some(&rasterized),
            written_file_bytes: Some(100),
            outlined_svg_text: false,
            resolved_theme_name: "default-dark",
            resolved_window_mode: ResolvedWindowMode::Dark,
            resolved_font_family: "JetBrains Mono",
            outcome: &CaptureOutcome::Command {
                exit_status: ChildExitStatus {
                    exit_code: 7,
                    signal: None,
                },
                process_exit_code: 0,
            },
        });
        let ignored_json: Value =
            serde_json::from_str(&format_json(&ignored_meta).expect("serializes")).expect("JSON");
        assert_eq!(ignored_json["capture"]["exit_code"], 7);
        assert_eq!(ignored_json["capture"]["signal"], Value::Null);
        assert_eq!(ignored_json["capture"]["ignored_exit_code"], true);
        assert_eq!(ignored_json["capture"]["process_exit_code"], 0);

        let signaled = sample_resolved(
            &["-o", "a.png", "--json", "--", "sleep"],
            StdinKind::Terminal,
        );
        let signal_meta = build_capture_metadata(CaptureMetadataInput {
            resolved: &signaled,
            document: &document,
            svg: &svg,
            rasterized: Some(&rasterized),
            written_file_bytes: Some(100),
            outlined_svg_text: false,
            resolved_theme_name: "default-dark",
            resolved_window_mode: ResolvedWindowMode::Dark,
            resolved_font_family: "JetBrains Mono",
            outcome: &CaptureOutcome::Command {
                exit_status: ChildExitStatus {
                    exit_code: 1,
                    signal: Some(String::from("TERM")),
                },
                process_exit_code: 143,
            },
        });
        let signal_json: Value =
            serde_json::from_str(&format_json(&signal_meta).expect("serializes")).expect("JSON");
        assert_eq!(signal_json["capture"]["exit_code"], Value::Null);
        assert_eq!(signal_json["capture"]["signal"], "TERM");
        assert_eq!(signal_json["capture"]["process_exit_code"], 143);

        let stdin_resolved = sample_resolved(&["-o", "stdin.png", "--json"], StdinKind::Piped);
        let stdin_doc = TerminalDocument {
            prompt_rows: Vec::new(),
            ..document
        };
        let stdin_meta = build_capture_metadata(CaptureMetadataInput {
            resolved: &stdin_resolved,
            document: &stdin_doc,
            svg: &svg,
            rasterized: Some(&rasterized),
            written_file_bytes: Some(100),
            outlined_svg_text: false,
            resolved_theme_name: "default-dark",
            resolved_window_mode: ResolvedWindowMode::Dark,
            resolved_font_family: "JetBrains Mono",
            outcome: &CaptureOutcome::Stdin,
        });
        let stdin_json: Value =
            serde_json::from_str(&format_json(&stdin_meta).expect("serializes")).expect("JSON");
        assert_eq!(stdin_json["capture"]["source"], "stdin");
        assert_eq!(stdin_json["capture"]["exit_code"], Value::Null);
        assert_eq!(stdin_json["capture"]["signal"], Value::Null);
        assert_eq!(stdin_json["capture"]["ignored_exit_code"], false);
        assert_eq!(stdin_json["capture"]["process_exit_code"], 0);
        assert_eq!(stdin_json["terminal"]["prompt_rows"], 0);
        let _ = PixelOutput::PngOnly;
    }

    #[test]
    fn builds_theme_list_and_window_theme_list_json() {
        let custom = vec![DiscoveredTheme {
            name: String::from("custom"),
            source: ThemeSource::SnapttyDir(PathBuf::from("/tmp/custom.conf")),
            metadata: ThemeMetadata {
                author: Some(String::from("Alice")),
                license: Some(String::from("MIT")),
                mode: Some(ResolvedWindowMode::Dark),
                preview: Some(ThemePreviewColors {
                    background: RgbColor::new(0x10, 0x20, 0x30),
                    foreground: RgbColor::new(0xee, 0xee, 0xee),
                    accents: [RgbColor::new(1, 2, 3); 6],
                }),
            },
        }];

        let custom_json: Value = serde_json::from_str(
            &format_json(&build_theme_list_metadata(&custom)).expect("serializes"),
        )
        .expect("JSON");
        assert_eq!(custom_json["themes"][0]["name"], "custom");
        assert_eq!(custom_json["themes"][0]["source"], "snaptty_dir");
        assert_eq!(custom_json["themes"][0]["path"], "/tmp/custom.conf");
        assert_eq!(custom_json["themes"][0]["mode"], "dark");
        assert_eq!(custom_json["themes"][0]["preview"]["background"], "#102030");

        let discovered_json: Value = serde_json::from_str(
            &format_json(&build_theme_list_metadata(&list_themes())).expect("serializes"),
        )
        .expect("JSON");
        assert!(
            discovered_json["themes"]
                .as_array()
                .is_some_and(|themes| themes.len() >= 2)
        );

        let window_json: Value = serde_json::from_str(
            &format_json(&build_window_theme_list_metadata(&WINDOW_THEMES)).expect("serializes"),
        )
        .expect("JSON");
        assert_eq!(window_json["window_themes"][0]["name"], "generic");
        assert_eq!(window_json["window_themes"][0]["available"], true);
        assert_eq!(
            window_json["window_themes"].as_array().map(Vec::len),
            Some(4)
        );
    }
}
