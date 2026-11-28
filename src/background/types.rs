use std::fmt;
use std::str::FromStr;

use serde::Deserialize;

use crate::theme::RgbColor;
use crate::window::{ShadowSpec, WindowFrameLayout};

/// 32-bit sRGBA color value with an 8-bit alpha channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbaColor {
    /// Red channel (`0..=255`).
    pub red: u8,
    /// Green channel (`0..=255`).
    pub green: u8,
    /// Blue channel (`0..=255`).
    pub blue: u8,
    /// Alpha channel (`0` = fully transparent, `255` = fully opaque).
    pub alpha: u8,
}

impl RgbaColor {
    /// Fully transparent black (`#00000000`).
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);

    /// Constructs an [`RgbaColor`] from 8-bit red, green, blue, and alpha channels.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// Constructs an [`RgbaColor`] from an [`RgbColor`] and an 8-bit alpha channel.
    #[must_use]
    pub const fn from_rgb(rgb: RgbColor, alpha: u8) -> Self {
        Self::new(rgb.red, rgb.green, rgb.blue, alpha)
    }

    /// Returns the underlying 24-bit RGB channels, discarding alpha.
    #[must_use]
    pub const fn rgb(self) -> RgbColor {
        RgbColor::new(self.red, self.green, self.blue)
    }

    /// Returns `true` when [`Self::alpha`] is zero.
    #[must_use]
    pub const fn is_fully_transparent(self) -> bool {
        self.alpha == 0
    }

    /// Returns `true` when [`Self::alpha`] is `255`.
    #[must_use]
    pub const fn is_opaque(self) -> bool {
        self.alpha == u8::MAX
    }

    /// Returns normalized alpha opacity in `0.0..=1.0`.
    #[must_use]
    pub fn opacity(self) -> f64 {
        f64::from(self.alpha) / 255.0
    }

    /// Formats the RGB channels as a lowercase `#rrggbb` string.
    #[must_use]
    pub fn to_rgb_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }

    /// Formats all four channels as a lowercase `#rrggbbaa` string.
    #[must_use]
    pub fn to_rgba_hex(self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            self.red, self.green, self.blue, self.alpha
        )
    }
}

impl From<RgbColor> for RgbaColor {
    fn from(rgb: RgbColor) -> Self {
        Self::from_rgb(rgb, u8::MAX)
    }
}

impl fmt::Display for RgbaColor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_opaque() {
            write!(
                formatter,
                "#{:02x}{:02x}{:02x}",
                self.red, self.green, self.blue
            )
        } else {
            write!(
                formatter,
                "#{:02x}{:02x}{:02x}{:02x}",
                self.red, self.green, self.blue, self.alpha
            )
        }
    }
}

/// Finite CSS linear-gradient angle canonicalized into `[0.0, 360.0)` degrees clockwise from north.
#[derive(Debug, Clone, Copy)]
pub struct GradientAngle {
    degrees: f64,
}

impl GradientAngle {
    /// Constructs a canonical [`GradientAngle`] from degrees.
    ///
    /// # Errors
    ///
    /// Returns an error if `degrees` is non-finite (`NaN` or infinite).
    pub fn from_degrees(degrees: f64) -> anyhow::Result<Self> {
        if !degrees.is_finite() {
            anyhow::bail!("Gradient angle must be finite");
        }

        let wrapped = degrees.rem_euclid(360.0);
        let canonical = if wrapped >= 360.0 || wrapped == 0.0 {
            0.0
        } else {
            wrapped
        };

        Ok(Self { degrees: canonical })
    }

    /// Returns the canonical angle in degrees (`0.0 <= degrees < 360.0`).
    #[must_use]
    pub const fn degrees(self) -> f64 {
        self.degrees
    }

    /// Returns the angle converted to radians.
    #[must_use]
    pub const fn radians(self) -> f64 {
        self.degrees.to_radians()
    }
}

impl PartialEq for GradientAngle {
    fn eq(&self, other: &Self) -> bool {
        self.degrees.to_bits() == other.degrees.to_bits()
    }
}

impl Eq for GradientAngle {}

/// Direction of a CSS linear gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientDirection {
    /// Explicit CSS angle clockwise from top (`0deg` points up, `90deg` points right).
    Angle(GradientAngle),
    /// Keyword `to top` (equivalent to `0deg`).
    ToTop,
    /// Keyword `to right` (equivalent to `90deg`).
    ToRight,
    /// Keyword `to bottom` (default CSS gradient direction, equivalent to `180deg`).
    ToBottom,
    /// Keyword `to left` (equivalent to `270deg`).
    ToLeft,
    /// Keyword `to top right` (magic corner vector perpendicular to bottom-right diagonal).
    ToTopRight,
    /// Keyword `to bottom right` (magic corner vector perpendicular to top-right diagonal).
    ToBottomRight,
    /// Keyword `to bottom left` (magic corner vector perpendicular to top-left diagonal).
    ToBottomLeft,
    /// Keyword `to top left` (magic corner vector perpendicular to bottom-left diagonal).
    ToTopLeft,
}

/// Finite gradient color-stop offset percentage in `0.0..=100.0`.
#[derive(Debug, Clone, Copy)]
pub struct StopOffsetPercent {
    percent: f64,
}

impl StopOffsetPercent {
    /// Constructs a validated [`StopOffsetPercent`] in `0.0..=100.0`.
    ///
    /// # Errors
    ///
    /// Returns an error if `percent` is non-finite or outside `0.0..=100.0`.
    pub fn new(percent: f64) -> anyhow::Result<Self> {
        if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
            anyhow::bail!("Gradient stop position `{percent}%` must be between 0% and 100%");
        }

        let canonical = if percent == 0.0 { 0.0 } else { percent };

        Ok(Self { percent: canonical })
    }

    /// Returns the stop offset as a percentage in `0.0..=100.0`.
    #[must_use]
    pub const fn percent(self) -> f64 {
        self.percent
    }

    /// Returns the stop offset normalized to `0.0..=1.0`.
    #[must_use]
    pub fn fraction(self) -> f64 {
        self.percent / 100.0
    }
}

impl PartialEq for StopOffsetPercent {
    fn eq(&self, other: &Self) -> bool {
        self.percent.to_bits() == other.percent.to_bits()
    }
}

impl Eq for StopOffsetPercent {}

/// Single color stop in a parsed CSS linear gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradientStop {
    /// Stop color (including alpha).
    pub color: RgbaColor,
    /// Optional explicit stop position percentage in `0.0..=100.0`.
    pub position: Option<StopOffsetPercent>,
}

/// Validated CSS `linear-gradient(...)` specification with at least two stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinearGradientSpec {
    /// Gradient line direction.
    pub direction: GradientDirection,
    /// Ordered list of at least two color stops.
    pub stops: Vec<GradientStop>,
}

impl LinearGradientSpec {
    /// Constructs a [`LinearGradientSpec`] ensuring at least two color stops are provided.
    ///
    /// # Errors
    ///
    /// Returns an error if `stops` contains fewer than two entries.
    pub fn new(direction: GradientDirection, stops: Vec<GradientStop>) -> anyhow::Result<Self> {
        if stops.len() < 2 {
            anyhow::bail!("Linear gradient requires at least 2 color stops");
        }

        Ok(Self { direction, stops })
    }
}

/// Outer canvas backdrop specification parsed from `--background` or `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundSpec {
    /// Transparent canvas behind the window frame.
    Transparent,
    /// Solid RGBA color fill.
    Solid(RgbaColor),
    /// CSS-style `linear-gradient(...)` backdrop.
    LinearGradient(LinearGradientSpec),
}

impl FromStr for BackgroundSpec {
    type Err = anyhow::Error;

    fn from_str(input: &str) -> anyhow::Result<Self> {
        super::parser::parse_background(input)
    }
}

impl<'de> Deserialize<'de> for BackgroundSpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Self::from_str(&raw).map_err(serde::de::Error::custom)
    }
}

/// Normalized gradient stop ready for SVG `<stop>` emission.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedGradientStop {
    /// Stop color (including alpha).
    pub color: RgbaColor,
    /// Monotonically non-decreasing offset in `0.0..=1.0`.
    pub offset: f64,
}

/// Pixel-projected CSS linear gradient ready for SVG `userSpaceOnUse` `<linearGradient>`.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedLinearGradient {
    /// Gradient start X coordinate in logical pixels.
    pub x1_pixels: f64,
    /// Gradient start Y coordinate in logical pixels.
    pub y1_pixels: f64,
    /// Gradient end X coordinate in logical pixels.
    pub x2_pixels: f64,
    /// Gradient end Y coordinate in logical pixels.
    pub y2_pixels: f64,
    /// Normalized color stops ordered from `0.0` to `1.0`.
    pub stops: Vec<ResolvedGradientStop>,
}

/// Concrete canvas backdrop resolved for a fixed canvas size.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedBackdrop {
    /// Transparent outer canvas (no backdrop fill needed).
    Transparent,
    /// Solid non-transparent RGBA fill.
    Solid(RgbaColor),
    /// Pixel-projected linear gradient fill.
    LinearGradient(ResolvedLinearGradient),
}

/// Render-ready outer canvas geometry, backdrop, and optional window drop shadow.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasLayout {
    /// Total outer canvas width in logical pixels.
    pub canvas_width_pixels: f64,
    /// Total outer canvas height in logical pixels.
    pub canvas_height_pixels: f64,
    /// Horizontal offset of the window frame inside the outer canvas in logical pixels.
    pub window_origin_x_pixels: f64,
    /// Vertical offset of the window frame inside the outer canvas in logical pixels.
    pub window_origin_y_pixels: f64,
    /// Concrete backdrop fill for the outer canvas.
    pub backdrop: ResolvedBackdrop,
    /// Window drop shadow parameters, or `None` when disabled.
    pub shadow: Option<ShadowSpec>,
}

/// Frame-independent outer canvas styling resolved from config, CLI, and window chrome.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasStyle {
    /// Parsed outer canvas background specification.
    pub background: BackgroundSpec,
    /// Uniform outer canvas margin around the window frame in logical pixels.
    pub padding_pixels: u32,
    /// Drop shadow parameters when enabled, or `None` when disabled.
    pub shadow: Option<ShadowSpec>,
}

impl CanvasStyle {
    /// Computes concrete outer canvas dimensions, window origin, and backdrop for `frame`.
    #[must_use]
    pub fn layout_for_frame(&self, frame: WindowFrameLayout) -> CanvasLayout {
        let padding = f64::from(self.padding_pixels);
        let canvas_width_pixels = padding.mul_add(2.0, frame.frame_width_pixels);
        let canvas_height_pixels = padding.mul_add(2.0, frame.frame_height_pixels);

        let backdrop = match &self.background {
            BackgroundSpec::Transparent => ResolvedBackdrop::Transparent,
            BackgroundSpec::Solid(color) if color.is_fully_transparent() => {
                ResolvedBackdrop::Transparent
            }
            BackgroundSpec::Solid(color) => ResolvedBackdrop::Solid(*color),
            BackgroundSpec::LinearGradient(spec) => {
                ResolvedBackdrop::LinearGradient(super::gradient::resolve_linear_gradient(
                    spec,
                    canvas_width_pixels,
                    canvas_height_pixels,
                ))
            }
        };

        CanvasLayout {
            canvas_width_pixels,
            canvas_height_pixels,
            window_origin_x_pixels: padding,
            window_origin_y_pixels: padding,
            backdrop,
            shadow: self.shadow,
        }
    }
}
