use std::sync::Arc;

use anyhow::Context as _;
use resvg::usvg::{Options, Tree, WriteOptions};

use super::fonts::LoadedFonts;
use super::types::RenderedSvg;

/// Converts `<text>` elements in `svg` into vector `<path>` glyph outlines using `fonts`.
///
/// # Errors
///
/// Returns an error if the generated SVG document fails to parse via `usvg`.
pub fn outline_svg_text(svg: &RenderedSvg, fonts: &LoadedFonts) -> anyhow::Result<String> {
    let options = Options {
        font_family: fonts.font_stack.primary_family().to_owned(),
        fontdb: Arc::clone(&fonts.database),
        ..Options::default()
    };

    let tree = Tree::from_str(&svg.xml, &options)
        .context("Failed to parse generated SVG document for text outlining")?;

    let mut outlined = tree.to_string(&WriteOptions {
        preserve_text: false,
        ..WriteOptions::default()
    });
    if !outlined.ends_with('\n') {
        outlined.push('\n');
    }

    Ok(outlined)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;
    use std::sync::Arc;

    use resvg::tiny_skia::{Pixmap, Transform};
    use resvg::usvg::{Options, Tree, fontdb};

    use crate::background::{BackgroundSpec, resolve_canvas_style};
    use crate::cli::{WindowMode, WindowTheme};
    use crate::render::{CellMetrics, build_svg, load_font_database};
    use crate::terminal::{
        CellStyle, PositionedCell, TerminalColor, TerminalDocument, TerminalRow,
    };
    use crate::theme::load_theme;
    use crate::window::resolve_window_chrome;

    use super::outline_svg_text;

    #[test]
    fn outlines_svg_text_to_paths_and_preserves_filter_and_gradient() {
        let fonts = load_font_database("JetBrains Mono").expect("bundled fonts load");
        let theme = load_theme("default-dark").expect("bundled theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Macos, WindowMode::Auto, &theme.palette)
            .expect("chrome resolves");
        let background = "linear-gradient(135deg, #667eea, #764ba2)"
            .parse::<BackgroundSpec>()
            .expect("gradient parses");
        let canvas = resolve_canvas_style(&background, 16, true, &chrome);

        let doc = TerminalDocument {
            columns: 12,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![
                    PositionedCell {
                        column: 0,
                        width_columns: 1,
                        text: String::from("\u{e0b0}"),
                        style: CellStyle {
                            foreground: TerminalColor::Ansi(2),
                            ..CellStyle::default()
                        },
                    },
                    PositionedCell {
                        column: 2,
                        width_columns: 1,
                        text: String::from("O"),
                        style: CellStyle {
                            foreground: TerminalColor::Ansi(6),
                            ..CellStyle::default()
                        },
                    },
                    PositionedCell {
                        column: 3,
                        width_columns: 1,
                        text: String::from("K"),
                        style: CellStyle {
                            foreground: TerminalColor::Ansi(6),
                            ..CellStyle::default()
                        },
                    },
                ],
            }],
            truncated_row_count: 0,
            title: Some(String::from("test")),
        };

        let metrics =
            CellMetrics::from_font_size_pixels(NonZeroU16::new(14).expect("14 is non-zero"));
        let svg = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            metrics,
            &fonts.font_stack,
        );

        let outlined = outline_svg_text(&svg, &fonts).expect("SVG text outlines cleanly");
        assert!(outlined.ends_with('\n'));
        assert!(
            !outlined.contains("<text"),
            "unexpected <text> in outlined SVG"
        );
        assert!(
            !outlined.contains("<tspan"),
            "unexpected <tspan> in outlined SVG"
        );
        assert!(
            !outlined.contains("font-family="),
            "unexpected font-family attribute in outlined SVG"
        );
        assert!(
            outlined.contains("<path"),
            "expected vector <path> glyph outlines"
        );
        assert!(
            outlined.contains("<filter"),
            "expected drop-shadow <filter> preserved"
        );
        assert!(
            outlined.contains("<linearGradient"),
            "expected backdrop <linearGradient> preserved"
        );
    }

    #[test]
    fn outlined_svg_rasterizes_visibly_without_any_loaded_fonts() {
        let fonts = load_font_database("JetBrains Mono").expect("bundled fonts load");
        let theme = load_theme("default-dark").expect("bundled theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);

        let doc = TerminalDocument {
            columns: 8,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![
                    PositionedCell {
                        column: 0,
                        width_columns: 1,
                        text: String::from("\u{e0b0}"),
                        style: CellStyle {
                            foreground: TerminalColor::Ansi(6),
                            ..CellStyle::default()
                        },
                    },
                    PositionedCell {
                        column: 2,
                        width_columns: 1,
                        text: String::from("H"),
                        style: CellStyle {
                            foreground: TerminalColor::Ansi(6),
                            ..CellStyle::default()
                        },
                    },
                    PositionedCell {
                        column: 3,
                        width_columns: 1,
                        text: String::from("i"),
                        style: CellStyle {
                            foreground: TerminalColor::Ansi(6),
                            ..CellStyle::default()
                        },
                    },
                ],
            }],
            truncated_row_count: 0,
            title: Some(String::from("fontless")),
        };

        let metrics =
            CellMetrics::from_font_size_pixels(NonZeroU16::new(14).expect("14 is non-zero"));
        let svg = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            metrics,
            &fonts.font_stack,
        );

        let outlined = outline_svg_text(&svg, &fonts).expect("SVG text outlines cleanly");

        let empty_font_options = Options {
            fontdb: Arc::new(fontdb::Database::new()),
            ..Options::default()
        };
        let tree = Tree::from_str(&outlined, &empty_font_options)
            .expect("outlined SVG parses without any fonts");
        let size = tree.size();

        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "test SVG dimensions are positive and small"
        )]
        let mut pixmap = Pixmap::new(size.width().ceil() as u32, size.height().ceil() as u32)
            .expect("allocate pixmap");
        resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());

        let cyan_pixels = pixmap
            .pixels()
            .iter()
            .filter(|pixel| pixel.green() > 120 && pixel.blue() > 120 && pixel.red() < 50)
            .count();
        assert!(
            cyan_pixels > 20,
            "expected visible outlined cyan glyph pixels with empty fontdb, found {cyan_pixels}"
        );
    }
}
