use crate::cli::WindowTheme;
use crate::theme::{ResolvedWindowMode, RgbColor};

/// Metadata describing a built-in window chrome theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowThemeInfo {
    /// Strongly typed CLI/config theme variant.
    pub theme: WindowTheme,
    /// CLI name (`generic`, `macos`, `windows`, `linux`, `teletype`).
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

/// Horizontal edge relative to which a window control button is anchored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlHorizontalAnchor {
    /// Offset measured rightward from the outer window frame's left edge.
    LeftEdge,
    /// Offset measured leftward from the outer window frame's right edge.
    RightEdge,
}

/// Vector icon glyph drawn inside a window control button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowControlGlyph {
    /// Minimize window icon.
    Minimize,
    /// Maximize or restore window icon.
    Maximize,
    /// Close window icon.
    Close,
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
        /// Outline stroke width in logical pixels when `stroke` is present.
        stroke_width_pixels: f64,
    },
    /// Circular pill button containing a crisp vector window control glyph.
    CircularIconButton {
        /// Horizontal edge from which `center_x_offset_pixels` is measured.
        anchor: ControlHorizontalAnchor,
        /// Horizontal center offset in logical pixels from `anchor`.
        center_x_offset_pixels: f64,
        /// Vertical center offset in logical pixels from the window frame's top edge.
        center_y_pixels: f64,
        /// Pill circle radius in logical pixels.
        radius_pixels: f64,
        /// Pill background fill color.
        background: RgbColor,
        /// Window control glyph rendered centered inside the pill.
        glyph: WindowControlGlyph,
        /// Stroke color of the glyph.
        glyph_color: RgbColor,
    },
    /// Borderless vector window control glyph positioned in the titlebar strip.
    FlatIconButton {
        /// Horizontal edge from which `center_x_offset_pixels` is measured.
        anchor: ControlHorizontalAnchor,
        /// Horizontal center offset in logical pixels from `anchor`.
        center_x_offset_pixels: f64,
        /// Vertical center offset in logical pixels from the window frame's top edge.
        center_y_pixels: f64,
        /// Window control glyph rendered at the button center.
        glyph: WindowControlGlyph,
        /// Stroke color of the glyph.
        glyph_color: RgbColor,
    },
}

/// Geometry and color specification for a Windows Terminal style active tab strip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowsTabStripSpec {
    /// Active tab background fill color.
    pub tab_background: RgbColor,
    /// Hairline border stroke along the active tab's left, top, and right edges.
    pub tab_border: RgbColor,
    /// Title text and close glyph color inside the active tab.
    pub tab_text: RgbColor,
    /// Mini terminal badge background fill color.
    pub badge_background: RgbColor,
    /// Mini terminal badge border stroke color.
    pub badge_border: RgbColor,
    /// Stroke color for the `>_` glyph inside the mini terminal badge.
    pub badge_glyph: RgbColor,
    /// Color for the `+ | ⌄` split accessory next to the active tab.
    pub strip_accessory_color: RgbColor,
    /// Horizontal inset from the window's left edge to the active tab's left edge.
    pub tab_left_inset_pixels: f64,
    /// Vertical inset from the window's top edge to the active tab's top edge.
    pub tab_top_inset_pixels: f64,
    /// Top corner radius of the active tab in logical pixels.
    pub tab_corner_radius_pixels: f64,
    /// Minimum active tab width in logical pixels on standard-width windows.
    pub tab_min_width_pixels: f64,
    /// Maximum active tab width in logical pixels before truncating with an ellipsis.
    pub tab_max_width_pixels: f64,
    /// Right-side horizontal width reserved for `+ | ⌄` and caption controls when sizing the tab.
    pub right_strip_reserve_pixels: f64,
    /// Total horizontal width occupied by the right-aligned caption buttons in logical pixels.
    pub caption_controls_width_pixels: f64,
}

/// Geometry and color specification for a tactile hardware bezel chrome frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TeletypeBezelSpec {
    /// Outer matte bezel thickness on the left, right, and bottom edges in logical pixels.
    pub bezel_thickness_pixels: f64,
    /// Corner radius of the recessed terminal display well in logical pixels.
    pub well_corner_radius_pixels: f64,
    /// Recessed groove fill color used for acoustic louvers, LED collar, and untitled grooves.
    pub groove_color: RgbColor,
    /// Power indicator LED jewel fill color.
    pub led_color: RgbColor,
    /// Hairline border stroke surrounding the recessed terminal display well.
    pub well_border_color: RgbColor,
    /// Opacity of the inner top-lip shadow inside the recessed display well in `0.0..=1.0`.
    pub well_top_shadow_opacity: f64,
    /// Background fill color of the centered title nameplate pill.
    pub nameplate_fill: RgbColor,
    /// Border stroke color of the centered title nameplate pill and keycap base.
    pub nameplate_border: RgbColor,
    /// Silk-screened `SNAPTTY` brand label color.
    pub brand_text_color: RgbColor,
    /// Outer keycap detent base fill color.
    pub keycap_base_fill: RgbColor,
    /// Raised keycap top face fill color.
    pub keycap_top_fill: RgbColor,
    /// Raised keycap top face border stroke color.
    pub keycap_top_stroke: RgbColor,
    /// Minimum centered nameplate pill width in logical pixels on standard-width windows.
    pub nameplate_min_width_pixels: f64,
    /// Maximum centered nameplate pill width in logical pixels before truncating with an ellipsis.
    pub nameplate_max_width_pixels: f64,
    /// Horizontal width reserved on each side of the centered nameplate pill in logical pixels.
    pub header_side_clearance_pixels: f64,
}

/// Titlebar rendering layout for a window chrome theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TitlebarLayout {
    /// Single solid titlebar band with a full-width divider and standard text title.
    Standard {
        /// SVG `font-weight` applied to the titlebar text.
        title_font_weight: u16,
        /// Horizontal clearance reserved on both sides of the title text in logical pixels.
        title_horizontal_clearance_pixels: f64,
    },
    /// Windows Terminal tab strip featuring an active tab when a title is visible.
    WindowsTabStrip(WindowsTabStripSpec),
    /// Tactile hardware bezel wrapping a recessed terminal display well.
    TeletypeBezel(TeletypeBezelSpec),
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
    /// Optional subtle inner edge highlight stroke color.
    pub inner_highlight: Option<RgbColor>,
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
    /// Titlebar layout strategy and typography settings.
    pub titlebar: TitlebarLayout,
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
