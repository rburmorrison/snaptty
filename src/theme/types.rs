use std::fmt;
use std::path::PathBuf;

use serde::Serialize;

use crate::cli::WindowMode;

/// WCAG 2.x relative luminance threshold separating dark and light backgrounds.
pub const LIGHT_LUMINANCE_THRESHOLD: f64 = 0.179;

/// 24-bit sRGB color value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbColor {
    /// Red channel (`0..=255`).
    pub red: u8,
    /// Green channel (`0..=255`).
    pub green: u8,
    /// Blue channel (`0..=255`).
    pub blue: u8,
}

impl RgbColor {
    /// Constructs an [`RgbColor`] from 8-bit red, green, and blue channels.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    /// Parses a `#RGB` or `#RRGGBB` hexadecimal color string case-insensitively.
    ///
    /// # Errors
    ///
    /// Returns an error if `input` does not start with `#`, has an unsupported length, or contains
    /// non-hexadecimal digits.
    pub fn parse_hex(input: &str) -> anyhow::Result<Self> {
        let trimmed = input.trim();
        let Some(digits) = trimmed.strip_prefix('#') else {
            anyhow::bail!("Invalid hex color `{trimmed}`: expected `#RGB` or `#RRGGBB`");
        };

        let bytes = digits.as_bytes();
        match bytes {
            [r, g, b] => {
                let red = parse_nibble(*r, trimmed)? * 17;
                let green = parse_nibble(*g, trimmed)? * 17;
                let blue = parse_nibble(*b, trimmed)? * 17;
                Ok(Self::new(red, green, blue))
            }
            [r1, r2, g1, g2, b1, b2] => {
                let red = parse_byte(*r1, *r2, trimmed)?;
                let green = parse_byte(*g1, *g2, trimmed)?;
                let blue = parse_byte(*b1, *b2, trimmed)?;
                Ok(Self::new(red, green, blue))
            }
            _ => anyhow::bail!("Invalid hex color `{trimmed}`: expected `#RGB` or `#RRGGBB`"),
        }
    }

    /// Formats this color as a lowercase `#rrggbb` string.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }

    /// Computes WCAG 2.x relative luminance in `0.0..=1.0`.
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        let red_linear = linearize_srgb_channel(self.red);
        let green_linear = linearize_srgb_channel(self.green);
        let blue_linear = linearize_srgb_channel(self.blue);

        0.2126_f64.mul_add(
            red_linear,
            0.7152_f64.mul_add(green_linear, 0.0722 * blue_linear),
        )
    }

    /// Computes the WCAG contrast ratio (`1.0..=21.0`) between this color and `other`.
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let first = self.relative_luminance();
        let second = other.relative_luminance();
        let (lighter, darker) = if first >= second {
            (first, second)
        } else {
            (second, first)
        };

        (lighter + 0.05) / (darker + 0.05)
    }

    /// Linearly blends `self` toward `target` by `target_weight` (clamped to `0.0..=1.0`).
    #[must_use]
    pub fn blend(self, target: Self, target_weight: f64) -> Self {
        let weight = target_weight.clamp(0.0, 1.0);
        Self {
            red: blend_channel(self.red, target.red, weight),
            green: blend_channel(self.green, target.green, weight),
            blue: blend_channel(self.blue, target.blue, weight),
        }
    }
}

impl fmt::Display for RgbColor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "#{:02x}{:02x}{:02x}",
            self.red, self.green, self.blue
        )
    }
}

fn parse_nibble(byte: u8, original: &str) -> anyhow::Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => anyhow::bail!("Invalid hex color `{original}`: expected `#RGB` or `#RRGGBB`"),
    }
}

fn parse_byte(high: u8, low: u8, original: &str) -> anyhow::Result<u8> {
    let high_nibble = parse_nibble(high, original)?;
    let low_nibble = parse_nibble(low, original)?;
    Ok((high_nibble << 4) | low_nibble)
}

fn linearize_srgb_channel(channel: u8) -> f64 {
    let normalized = f64::from(channel) / 255.0;
    if normalized <= 0.04045 {
        normalized / 12.92
    } else {
        ((normalized + 0.055) / 1.055).powf(2.4)
    }
}

fn blend_channel(from: u8, to: u8, weight: f64) -> u8 {
    let delta = f64::from(to) - f64::from(from);
    let blended = delta
        .mul_add(weight, f64::from(from))
        .round()
        .clamp(0.0, 255.0);

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "blended is rounded and clamped to 0.0..=255.0 before converting to u8"
    )]
    {
        blended as u8
    }
}

/// Concrete light or dark variant resolved from [`WindowMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResolvedWindowMode {
    /// Light window chrome variant.
    Light,
    /// Dark window chrome variant.
    Dark,
}

/// Kitty `cursor_text_color` directive value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorTextColor {
    /// Explicit cursor glyph color.
    Color(RgbColor),
    /// Match the cell's underlying background color.
    Background,
}

/// Optional Kitty chrome hints used to harmonize window frames with a theme.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChromeAccentHints {
    /// Optional border accent (`active_border_color`).
    pub active_border_color: Option<RgbColor>,
    /// Optional tab bar / header background (`tab_bar_background`).
    pub tab_bar_background: Option<RgbColor>,
}

/// Parsed Kitty terminal color palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorTheme {
    /// Default terminal text color (`foreground`).
    pub foreground: RgbColor,
    /// Default terminal canvas color (`background`).
    pub background: RgbColor,
    /// Standard 16 ANSI palette colors (`color0`–`color15`).
    pub ansi: [RgbColor; 16],
    /// Cursor fill color (`cursor`), or `None` when set to `none`.
    pub cursor: Option<RgbColor>,
    /// Text color under the cursor (`cursor_text_color`), or `None` when set to `none`.
    pub cursor_text_color: Option<CursorTextColor>,
    /// Selected text foreground color (`selection_foreground`), or `None` when `none`.
    pub selection_foreground: Option<RgbColor>,
    /// Selected text background color (`selection_background`), or `None` when `none`.
    pub selection_background: Option<RgbColor>,
    /// Optional window chrome color hints parsed from the theme.
    pub chrome_accents: ChromeAccentHints,
}

impl ColorTheme {
    /// Returns the ANSI palette entry for `index` in `0..16`.
    #[must_use]
    pub const fn ansi_color(&self, index: u8) -> Option<RgbColor> {
        let slot = index as usize;
        if slot < self.ansi.len() {
            Some(self.ansi[slot])
        } else {
            None
        }
    }

    /// Returns the WCAG relative luminance of [`Self::background`].
    #[must_use]
    pub fn background_luminance(&self) -> f64 {
        self.background.relative_luminance()
    }

    /// Classifies [`Self::background`] as naturally light or dark.
    #[must_use]
    pub fn natural_window_mode(&self) -> ResolvedWindowMode {
        if self.background_luminance() >= LIGHT_LUMINANCE_THRESHOLD {
            ResolvedWindowMode::Light
        } else {
            ResolvedWindowMode::Dark
        }
    }

    /// Resolves a user-requested [`WindowMode`] against this theme's background luminance.
    #[must_use]
    pub fn resolve_window_mode(&self, requested: WindowMode) -> ResolvedWindowMode {
        match requested {
            WindowMode::Light => ResolvedWindowMode::Light,
            WindowMode::Dark => ResolvedWindowMode::Dark,
            WindowMode::Auto => self.natural_window_mode(),
        }
    }

    /// Extracts compact preview colors (`background`, `foreground`, and ANSI `color1`–`color6`).
    #[must_use]
    pub const fn preview_colors(&self) -> ThemePreviewColors {
        ThemePreviewColors {
            background: self.background,
            foreground: self.foreground,
            accents: [
                self.ansi[1],
                self.ansi[2],
                self.ansi[3],
                self.ansi[4],
                self.ansi[5],
                self.ansi[6],
            ],
        }
    }
}

/// Compact color sample used to render terminal swatches in `--list-themes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePreviewColors {
    /// Terminal background color.
    pub background: RgbColor,
    /// Terminal foreground color.
    pub foreground: RgbColor,
    /// First six chromatic ANSI palette entries (`color1` through `color6`).
    pub accents: [RgbColor; 6],
}

/// Optional creator, licensing, and preview metadata for a discovered theme.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ThemeMetadata {
    /// Theme author or maintainer attribution.
    pub author: Option<String>,
    /// Theme license identifier or notice.
    pub license: Option<String>,
    /// Natural light or dark classification.
    pub mode: Option<ResolvedWindowMode>,
    /// Compact palette preview colors for `--list-themes`.
    pub preview: Option<ThemePreviewColors>,
}

/// Origin from which a Kitty color theme was loaded or discovered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeSource {
    /// Explicit `.conf` file path passed directly to `--theme` or `config.toml`.
    DirectFile(PathBuf),
    /// Theme file in the user's `snaptty` themes directory.
    SnapttyDir(PathBuf),
    /// Theme file in the user's Kitty themes directory.
    KittyDir(PathBuf),
    /// Theme inside Kitty's local `kitty-themes.zip` cache archive.
    KittyCache(PathBuf),
    /// Built-in `snaptty` theme compiled into the binary.
    Bundled,
    /// Verified Kitty theme inside the bundled `kitty-themes.zip` archive.
    BundledKitty,
}

/// Discovered Kitty color theme entry returned by theme listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredTheme {
    /// Theme name used with `--theme <NAME>`.
    pub name: String,
    /// Where the theme is located.
    pub source: ThemeSource,
    /// Optional creator, license, and swatch metadata.
    pub metadata: ThemeMetadata,
}

/// Resolved and parsed Kitty color theme ready for rendering and window chrome selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTheme {
    /// Theme name (or stem for a direct `.conf` file path).
    pub name: String,
    /// Discovery origin for this theme.
    pub source: ThemeSource,
    /// Parsed terminal color palette.
    pub palette: ColorTheme,
}
