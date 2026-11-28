use crate::cli::WindowTheme;
use crate::theme::{ResolvedWindowMode, RgbColor};

/// Metadata describing a built-in window chrome theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowThemeInfo {
    /// Strongly typed CLI/config theme variant.
    pub theme: WindowTheme,
    /// CLI name (`generic`, `macos`, `windows`, `linux`).
    pub name: &'static str,
    /// Short human-readable summary of the chrome style.
    pub description: &'static str,
    /// Whether rendering support for this window theme is currently implemented.
    pub implemented: bool,
}

/// Horizontal alignment of the window title text inside the titlebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleAlignment {
    /// Center the title across the window width.
    Centered,
    /// Align the title to the left side of the titlebar.
    Left,
}

/// Horizontal placement of window control buttons inside the titlebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAlignment {
    /// Omit window control buttons.
    None,
    /// Place window controls on the left edge of the titlebar.
    Left,
    /// Place window controls on the right edge of the titlebar.
    Right,
}

/// Geometric primitive describing a single window control button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowControlShape {
    /// Circular button positioned relative to the outer window frame's top-left corner.
    Circle {
        /// Horizontal center offset in logical pixels from the window frame's left edge.
        center_x_pixels: f64,
        /// Vertical center offset in logical pixels from the window frame's top edge.
        center_y_pixels: f64,
        /// Circle radius in logical pixels.
        radius_pixels: f64,
        /// Fill color of the button.
        fill: RgbColor,
        /// Optional outline stroke color.
        stroke: Option<RgbColor>,
    },
}

/// Drop shadow parameters applied beneath the outer window frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSpec {
    /// Horizontal shadow offset in logical pixels.
    pub offset_x_pixels: f64,
    /// Vertical shadow offset in logical pixels.
    pub offset_y_pixels: f64,
    /// Gaussian blur radius in logical pixels.
    pub blur_radius_pixels: f64,
    /// Base shadow color.
    pub color: RgbColor,
    /// Shadow opacity in `0.0..=1.0`.
    pub opacity: f64,
}

/// Dimensional metrics defining a window frame's proportions in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowMetrics {
    /// Outer corner radius in logical pixels.
    pub corner_radius_pixels: f64,
    /// Outer frame border stroke width in logical pixels.
    pub border_width_pixels: f64,
    /// Titlebar height in logical pixels.
    pub titlebar_height_pixels: f64,
    /// Horizontal inset inside the titlebar in logical pixels.
    pub titlebar_horizontal_padding_pixels: f64,
    /// Top padding between the titlebar divider and terminal viewport in logical pixels.
    pub content_padding_top_pixels: f64,
    /// Right padding between the terminal viewport and frame edge in logical pixels.
    pub content_padding_right_pixels: f64,
    /// Bottom padding between the terminal viewport and frame edge in logical pixels.
    pub content_padding_bottom_pixels: f64,
    /// Left padding between the frame edge and terminal viewport in logical pixels.
    pub content_padding_left_pixels: f64,
    /// Minimum outer window width in logical pixels so titlebar controls remain legible.
    pub minimum_width_pixels: f64,
}

/// Resolved color palette for rendering window chrome around a terminal viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowChromeColors {
    /// Titlebar background fill color.
    pub titlebar_background: RgbColor,
    /// Hairline divider separating the titlebar from the terminal body.
    pub titlebar_divider: RgbColor,
    /// Titlebar text color.
    pub title_text: RgbColor,
    /// Outer window border stroke color.
    pub border: RgbColor,
    /// Terminal viewport background fill color.
    pub terminal_background: RgbColor,
}

/// Outer window frame dimensions and terminal viewport origin in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowFrameLayout {
    /// Total outer window frame width in logical pixels (clamped to minimum width).
    pub frame_width_pixels: f64,
    /// Total outer window frame height in logical pixels.
    pub frame_height_pixels: f64,
    /// Horizontal offset of the terminal viewport inside the window frame.
    pub viewport_origin_x_pixels: f64,
    /// Vertical offset of the terminal viewport inside the window frame.
    pub viewport_origin_y_pixels: f64,
}

/// Resolved window chrome geometry, colors, controls, and shadow ready for SVG rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowChrome {
    /// Selected window chrome theme.
    pub theme: WindowTheme,
    /// Resolved light or dark chrome variant.
    pub mode: ResolvedWindowMode,
    /// Frame dimensions and paddings in logical pixels.
    pub metrics: WindowMetrics,
    /// Resolved chrome colors.
    pub colors: WindowChromeColors,
    /// Titlebar text alignment.
    pub title_alignment: TitleAlignment,
    /// Window control placement.
    pub control_alignment: ControlAlignment,
    /// Control primitives inside the titlebar.
    pub controls: Vec<WindowControlShape>,
    /// Drop shadow parameters when shadow rendering is enabled.
    pub shadow: ShadowSpec,
}

impl WindowChrome {
    /// Computes outer window frame dimensions and terminal viewport origin for a terminal viewport
    /// of size `(viewport_width_pixels, viewport_height_pixels)`.
    #[must_use]
    pub fn layout_for_viewport(
        &self,
        viewport_width_pixels: f64,
        viewport_height_pixels: f64,
    ) -> WindowFrameLayout {
        let unclamped_width = viewport_width_pixels
            + self.metrics.content_padding_left_pixels
            + self.metrics.content_padding_right_pixels;
        let frame_width_pixels = unclamped_width.max(self.metrics.minimum_width_pixels);
        let frame_height_pixels = self.metrics.titlebar_height_pixels
            + self.metrics.content_padding_top_pixels
            + viewport_height_pixels
            + self.metrics.content_padding_bottom_pixels;

        WindowFrameLayout {
            frame_width_pixels,
            frame_height_pixels,
            viewport_origin_x_pixels: self.metrics.content_padding_left_pixels,
            viewport_origin_y_pixels: self.metrics.titlebar_height_pixels
                + self.metrics.content_padding_top_pixels,
        }
    }
}
