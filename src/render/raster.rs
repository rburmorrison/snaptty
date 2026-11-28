use std::num::NonZeroU8;
use std::sync::Arc;

use anyhow::Context as _;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

use super::fonts::LoadedFonts;
use super::types::RenderedSvg;

/// Rasterizes a [`RenderedSvg`] into PNG bytes at `scale_factor` using `resvg` and `fonts`.
///
/// # Errors
///
/// Returns an error if the SVG document fails to parse, has invalid dimensions, exceeds
/// allocation limits, or fails PNG encoding.
pub fn rasterize_png(
    svg: &RenderedSvg,
    fonts: &LoadedFonts,
    scale_factor: NonZeroU8,
) -> anyhow::Result<Vec<u8>> {
    let options = Options {
        font_family: fonts.font_stack.primary_family().to_owned(),
        fontdb: Arc::clone(&fonts.database),
        ..Options::default()
    };

    let tree =
        Tree::from_str(&svg.xml, &options).context("Failed to parse generated SVG document")?;

    let scale = f32::from(scale_factor.get());
    let svg_size = tree.size();
    let pixel_width = positive_pixel_dimension(svg_size.width() * scale)
        .context("Rendered PNG width must be positive and finite")?;
    let pixel_height = positive_pixel_dimension(svg_size.height() * scale)
        .context("Rendered PNG height must be positive and finite")?;

    let mut pixmap = Pixmap::new(pixel_width, pixel_height).with_context(|| {
        format!("Failed to allocate {pixel_width}x{pixel_height} RGBA pixmap for PNG output")
    })?;

    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    pixmap
        .encode_png()
        .context("Failed to encode rasterized image as PNG")
}

fn positive_pixel_dimension(scaled: f32) -> anyhow::Result<u32> {
    if !scaled.is_finite() || scaled <= 0.0 {
        anyhow::bail!("Invalid non-positive raster dimension {scaled}");
    }

    let rounded = scaled.ceil();
    if rounded > f32::from(u16::MAX) * 4.0 {
        anyhow::bail!("Raster dimension {rounded}px exceeds safe bounds");
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rounded is verified finite, positive, and bounded well within u32::MAX"
    )]
    {
        Ok(rounded as u32)
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU8, NonZeroU16};

    use crate::background::{BackgroundSpec, resolve_canvas_style};
    use crate::cli::{WindowMode, WindowTheme};
    use crate::render::{CellMetrics, build_svg, load_font_database};
    use crate::terminal::{
        CellStyle, PositionedCell, TerminalColor, TerminalDocument, TerminalRow,
    };
    use crate::theme::load_theme;
    use crate::window::resolve_window_chrome;

    use super::rasterize_png;

    #[test]
    fn rasterizes_valid_hidpi_png_with_visible_text_and_nerd_icon() {
        let fonts = load_font_database("JetBrains Mono").expect("bundled fonts load");
        let theme = load_theme("default-dark").expect("bundled theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 16, true, &chrome);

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
                        style: CellStyle::default(),
                    },
                    PositionedCell {
                        column: 3,
                        width_columns: 1,
                        text: String::from("K"),
                        style: CellStyle::default(),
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

        let scale_1 = NonZeroU8::new(1).expect("1 is non-zero");
        let scale_2 = NonZeroU8::new(2).expect("2 is non-zero");
        let png_1x = rasterize_png(&svg, &fonts, scale_1).expect("1x PNG renders");
        let png_2x = rasterize_png(&svg, &fonts, scale_2).expect("2x PNG renders");

        assert_eq!(&png_1x[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png_2x[..8], b"\x89PNG\r\n\x1a\n");

        let width_1x = u32::from_be_bytes([png_1x[16], png_1x[17], png_1x[18], png_1x[19]]);
        let height_1x = u32::from_be_bytes([png_1x[20], png_1x[21], png_1x[22], png_1x[23]]);
        let width_2x = u32::from_be_bytes([png_2x[16], png_2x[17], png_2x[18], png_2x[19]]);
        let height_2x = u32::from_be_bytes([png_2x[20], png_2x[21], png_2x[22], png_2x[23]]);

        assert_eq!(width_2x, width_1x * 2);
        assert_eq!(height_2x, height_1x * 2);
    }
}
