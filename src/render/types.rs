use std::num::NonZeroU16;

use crate::background::ResolvedBackdrop;
use crate::window::ShadowSpec;

/// Bundled Nerd Font symbol fallback family name embedded in `SymbolsNerdFontMono-Regular.ttf`.
pub const NERD_FONT_SYMBOLS_FAMILY: &str = "Symbols Nerd Font Mono";

/// Logical pixel geometry for a single monospace character cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    /// Terminal font size in logical pixels.
    pub font_size_pixels: f64,
    /// Horizontal advance width of a single terminal column in logical pixels.
    pub cell_width_pixels: f64,
    /// Vertical line height of a terminal row in logical pixels.
    pub cell_height_pixels: f64,
    /// Distance from the top of a row to the text baseline in logical pixels.
    pub baseline_offset_pixels: f64,
    /// Distance from the top of a row to an underline stroke in logical pixels.
    pub underline_offset_pixels: f64,
    /// Distance from the top of a row to a strikethrough stroke in logical pixels.
    pub strikethrough_offset_pixels: f64,
    /// Stroke thickness for underline and strikethrough decorations in logical pixels.
    pub decoration_thickness_pixels: f64,
}

impl CellMetrics {
    /// Computes monospace cell metrics for `font_size_pixels` matching `JetBrains Mono`'s `0.60`
    /// advance-width ratio and `1.40` line-height ratio.
    #[must_use]
    pub fn from_font_size_pixels(font_size_pixels: NonZeroU16) -> Self {
        let size = f64::from(font_size_pixels.get());
        Self {
            font_size_pixels: size,
            cell_width_pixels: size * 0.60,
            cell_height_pixels: size * 1.40,
            baseline_offset_pixels: size * 1.05,
            underline_offset_pixels: size * 1.20,
            strikethrough_offset_pixels: size * 0.68,
            decoration_thickness_pixels: (size / 14.0).max(1.0),
        }
    }
}

/// Ordered CSS `font-family` stack used in generated SVG `<text>` elements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgFontStack {
    primary_family: String,
    nerd_fallback_family: String,
}

impl SvgFontStack {
    /// Creates an [`SvgFontStack`] with `primary_family` followed by the bundled Nerd Font
    /// symbols fallback and generic `monospace`.
    #[must_use]
    pub fn new(primary_family: impl Into<String>) -> Self {
        Self::with_fallback(primary_family, NERD_FONT_SYMBOLS_FAMILY)
    }

    /// Creates an [`SvgFontStack`] with an explicit Nerd Font fallback family name.
    #[must_use]
    pub fn with_fallback(
        primary_family: impl Into<String>,
        nerd_fallback_family: impl Into<String>,
    ) -> Self {
        Self {
            primary_family: primary_family.into(),
            nerd_fallback_family: nerd_fallback_family.into(),
        }
    }

    /// Primary monospace font family name.
    #[must_use]
    pub fn primary_family(&self) -> &str {
        &self.primary_family
    }

    /// Formats the CSS `font-family` attribute value.
    #[must_use]
    pub fn to_css_font_family(&self) -> String {
        let mut families = Vec::with_capacity(3);
        families.push(quote_css_family(&self.primary_family));

        if !self
            .nerd_fallback_family
            .eq_ignore_ascii_case(&self.primary_family)
        {
            families.push(quote_css_family(&self.nerd_fallback_family));
        }

        families.push(String::from("monospace"));
        families.join(", ")
    }
}

fn quote_css_family(family: &str) -> String {
    let escaped = family.replace('\\', "\\\\").replace('\'', "\\'");
    format!("'{escaped}'")
}

/// Precomputed geometry allowing PNG rasterization to render the backdrop and drop shadow
/// natively without running `resvg`'s full-canvas SVG `<feDropShadow>` filter.
#[derive(Debug, Clone, PartialEq)]
pub struct RasterShadowPlan {
    pub backdrop: ResolvedBackdrop,
    pub shadow: ShadowSpec,
    pub window_origin_x_pixels: f64,
    pub window_origin_y_pixels: f64,
    pub frame_width_pixels: f64,
    pub frame_height_pixels: f64,
    pub corner_radius_pixels: f64,
    /// Byte offset in [`RenderedSvg::xml`] where `<g clip-path="url(#window-clip)">` starts.
    pub window_group_byte_offset: usize,
}

/// Pure SVG document output with logical pixel dimensions.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedSvg {
    /// Complete UTF-8 SVG XML document.
    pub xml: String,
    /// Outer canvas width in logical pixels.
    pub width_pixels: f64,
    /// Outer canvas height in logical pixels.
    pub height_pixels: f64,
    pub(crate) raster_shadow_plan: Option<RasterShadowPlan>,
}
