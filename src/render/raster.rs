use std::num::NonZeroU8;
use std::sync::Arc;

use anyhow::Context as _;
use png::{BitDepth, ColorType, Compression, Encoder, Filter};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};

use super::fonts::LoadedFonts;
use super::shadow;
use super::svg::build_window_only_svg;
use super::types::RenderedSvg;

/// Selects which pixel buffers [`rasterize_image`] returns alongside encoded PNG bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelOutput {
    /// Return encoded PNG bytes only (skip RGBA demultiplication).
    PngOnly,
    /// Return both encoded PNG bytes and non-premultiplied RGBA8 pixels.
    PngAndStraightRgba,
}

/// Rasterized PNG bytes paired with physical dimensions and optional straight RGBA8 pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterizedImage {
    /// Encoded PNG file bytes.
    pub png_bytes: Vec<u8>,
    /// Image width in physical pixels.
    pub width_pixels: u32,
    /// Image height in physical pixels.
    pub height_pixels: u32,
    /// Non-premultiplied RGBA8 pixel buffer (`width_pixels * height_pixels * 4` bytes), populated
    /// only when [`PixelOutput::PngAndStraightRgba`] is requested.
    pub straight_rgba_bytes: Option<Vec<u8>>,
}

/// Rasterizes a [`RenderedSvg`] into PNG bytes and optional straight RGBA8 pixels at `scale_factor`.
///
/// # Errors
///
/// Returns an error if the SVG document fails to parse, has invalid dimensions, exceeds
/// allocation limits, or fails PNG encoding.
pub fn rasterize_image(
    svg: &RenderedSvg,
    fonts: &LoadedFonts,
    scale_factor: NonZeroU8,
    pixel_output: PixelOutput,
) -> anyhow::Result<RasterizedImage> {
    let options = Options {
        font_family: fonts.font_stack.primary_family().to_owned(),
        fontdb: Arc::clone(&fonts.database),
        ..Options::default()
    };

    let scale = f32::from(scale_factor.get());
    let (tree, shadow_plan) = if let Some(plan) = svg.raster_shadow_plan.as_ref() {
        let window_only_xml = build_window_only_svg(svg, plan);
        let tree = Tree::from_str(&window_only_xml, &options)
            .context("Failed to parse generated window SVG document")?;
        (tree, Some(plan))
    } else {
        let tree =
            Tree::from_str(&svg.xml, &options).context("Failed to parse generated SVG document")?;
        (tree, None)
    };

    let svg_size = tree.size();
    let pixel_width = positive_pixel_dimension(svg_size.width() * scale)
        .context("Rendered PNG width must be positive and finite")?;
    let pixel_height = positive_pixel_dimension(svg_size.height() * scale)
        .context("Rendered PNG height must be positive and finite")?;

    let mut pixmap = Pixmap::new(pixel_width, pixel_height).with_context(|| {
        format!("Failed to allocate {pixel_width}x{pixel_height} RGBA pixmap for PNG output")
    })?;

    if let Some(plan) = shadow_plan {
        shadow::paint_backdrop(
            &mut pixmap,
            &plan.backdrop,
            svg.width_pixels,
            svg.height_pixels,
            scale,
        );
        shadow::paint_drop_shadow(&mut pixmap, plan, scale);
    }

    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    let straight_rgba = demultiply_rgba_pixels(&pixmap);
    let png_bytes = encode_png_fast(pixel_width, pixel_height, &straight_rgba)
        .context("Failed to encode rasterized image as PNG")?;
    let straight_rgba_bytes = match pixel_output {
        PixelOutput::PngOnly => None,
        PixelOutput::PngAndStraightRgba => Some(straight_rgba),
    };

    Ok(RasterizedImage {
        png_bytes,
        width_pixels: pixel_width,
        height_pixels: pixel_height,
        straight_rgba_bytes,
    })
}

fn encode_png_fast(width: u32, height: u32, straight_rgba: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut png_bytes = Vec::with_capacity(straight_rgba.len() / 8 + 1024);
    {
        let mut encoder = Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        encoder.set_filter(Filter::Sub);

        let mut writer = encoder
            .write_header()
            .context("Failed to write PNG header")?;
        writer
            .write_image_data(straight_rgba)
            .context("Failed to write PNG pixel data")?;
    }

    Ok(png_bytes)
}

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
    rasterize_image(svg, fonts, scale_factor, PixelOutput::PngOnly).map(|image| image.png_bytes)
}

fn demultiply_rgba_pixels(pixmap: &Pixmap) -> Vec<u8> {
    let pixels = pixmap.pixels();
    let mut straight_bytes = Vec::with_capacity(pixels.len() * 4);

    for pixel in pixels {
        let straight = pixel.demultiply();
        straight_bytes.extend_from_slice(&[
            straight.red(),
            straight.green(),
            straight.blue(),
            straight.alpha(),
        ]);
    }

    straight_bytes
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

    #[test]
    fn rasterize_image_produces_matching_dimensions_and_straight_rgba_pixels() {
        let fonts = load_font_database("JetBrains Mono").expect("bundled fonts load");
        let theme = load_theme("default-dark").expect("bundled theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 16, true, &chrome);

        let doc = TerminalDocument {
            columns: 8,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![PositionedCell {
                    column: 0,
                    width_columns: 1,
                    text: String::from("A"),
                    style: CellStyle::default(),
                }],
            }],
            truncated_row_count: 0,
            title: Some(String::from("rgba")),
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
        let png_only = super::rasterize_image(&svg, &fonts, scale_1, super::PixelOutput::PngOnly)
            .expect("png-only rasterizes");
        assert!(png_only.straight_rgba_bytes.is_none());

        let image = super::rasterize_image(
            &svg,
            &fonts,
            scale_1,
            super::PixelOutput::PngAndStraightRgba,
        )
        .expect("image rasterizes");
        assert_eq!(&image.png_bytes[..8], b"\x89PNG\r\n\x1a\n");

        let expected_width =
            u32::from_be_bytes(image.png_bytes[16..20].try_into().expect("4 bytes"));
        let expected_height =
            u32::from_be_bytes(image.png_bytes[20..24].try_into().expect("4 bytes"));
        assert_eq!(image.width_pixels, expected_width);
        assert_eq!(image.height_pixels, expected_height);
        let straight_rgba = image
            .straight_rgba_bytes
            .as_deref()
            .expect("straight RGBA requested");
        assert_eq!(
            straight_rgba.len(),
            usize::try_from(image.width_pixels).expect("u32 fits usize")
                * usize::try_from(image.height_pixels).expect("u32 fits usize")
                * 4
        );

        // Transparent corner pixel (0, 0) stays transparent (0, 0, 0, 0).
        assert_eq!(&straight_rgba[..4], &[0, 0, 0, 0]);
        // Drop shadow pixels are semi-transparent black; unpremultiplied alpha should be > 0 and < 255.
        assert!(
            straight_rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|rgba| rgba[3] > 0 && rgba[3] < 255),
            "expected semi-transparent drop-shadow pixels in straight RGBA buffer"
        );
    }
}
