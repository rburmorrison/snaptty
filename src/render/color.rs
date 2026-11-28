use crate::terminal::{CellStyle, TerminalColor};
use crate::theme::{ColorTheme, RgbColor};

const DIM_OPACITY: f64 = 0.6;
const XTERM_CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// Concrete sRGB foreground/background colors and opacity resolved for a terminal cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedCellColors {
    /// Foreground text and decoration color.
    pub foreground: RgbColor,
    /// Optional explicit cell background fill (`None` lets the terminal backdrop show through).
    pub background: Option<RgbColor>,
    /// Foreground opacity in `0.0..=1.0` (reduced when SGR `dim` is active).
    pub foreground_opacity: f64,
    /// Whether glyph ink should be drawn (`false` for SGR `hidden`).
    pub draw_text: bool,
}

/// Resolves a [`TerminalColor`] against `theme`, falling back to `default` for
/// [`TerminalColor::Default`].
#[must_use]
pub fn resolve_terminal_color(
    color: TerminalColor,
    theme: &ColorTheme,
    default: RgbColor,
) -> RgbColor {
    match color {
        TerminalColor::Default => default,
        TerminalColor::Ansi(index) => theme.ansi_color(index).unwrap_or(default),
        TerminalColor::Indexed(index) => resolve_xterm_256_color(index, theme).unwrap_or(default),
        TerminalColor::Rgb(rgb) => rgb,
    }
}

/// Resolves foreground, optional background, opacity, and visibility for `style` against `theme`.
#[must_use]
pub fn resolve_cell_colors(style: &CellStyle, theme: &ColorTheme) -> ResolvedCellColors {
    let base_fg = resolve_terminal_color(style.foreground, theme, theme.foreground);
    let explicit_bg = match style.background {
        TerminalColor::Default => None,
        other => Some(resolve_terminal_color(other, theme, theme.background)),
    };

    let (foreground, background) = if style.attributes.inverse {
        let inverted_background = base_fg;
        let inverted_foreground = explicit_bg.unwrap_or(theme.background);
        (inverted_foreground, Some(inverted_background))
    } else {
        (base_fg, explicit_bg)
    };

    let foreground_opacity = if style.attributes.dim {
        DIM_OPACITY
    } else {
        1.0
    };

    ResolvedCellColors {
        foreground,
        background,
        foreground_opacity,
        draw_text: !style.attributes.hidden,
    }
}

fn resolve_xterm_256_color(index: u8, theme: &ColorTheme) -> Option<RgbColor> {
    if index < 16 {
        return theme.ansi_color(index);
    }

    if index < 232 {
        let cube_index = usize::from(index - 16);
        let red_index = cube_index / 36;
        let green_index = (cube_index % 36) / 6;
        let blue_index = cube_index % 6;

        return Some(RgbColor::new(
            XTERM_CUBE_LEVELS[red_index],
            XTERM_CUBE_LEVELS[green_index],
            XTERM_CUBE_LEVELS[blue_index],
        ));
    }

    let gray_step = index - 232;
    let level = 8_u8.saturating_add(gray_step.saturating_mul(10));
    Some(RgbColor::new(level, level, level))
}

#[cfg(test)]
mod tests {
    use crate::terminal::{CellAttributes, CellStyle, TerminalColor};
    use crate::theme::{ChromeAccentHints, ColorTheme, RgbColor};

    use super::{resolve_cell_colors, resolve_terminal_color};

    fn sample_theme() -> ColorTheme {
        let mut ansi = [RgbColor::new(0, 0, 0); 16];
        for (idx, slot) in ansi.iter_mut().enumerate() {
            let value = u8::try_from(idx * 16).unwrap_or(255);
            *slot = RgbColor::new(value, 10, 20);
        }

        ColorTheme {
            foreground: RgbColor::new(0xdd, 0xdd, 0xdd),
            background: RgbColor::new(0x11, 0x12, 0x13),
            ansi,
            cursor: None,
            cursor_text_color: None,
            selection_foreground: None,
            selection_background: None,
            chrome_accents: ChromeAccentHints::default(),
        }
    }

    #[test]
    fn resolves_xterm_cube_and_grayscale_indices() {
        let theme = sample_theme();
        assert_eq!(
            resolve_terminal_color(TerminalColor::Indexed(16), &theme, theme.foreground),
            RgbColor::new(0, 0, 0)
        );
        assert_eq!(
            resolve_terminal_color(TerminalColor::Indexed(196), &theme, theme.foreground),
            RgbColor::new(255, 0, 0)
        );
        assert_eq!(
            resolve_terminal_color(TerminalColor::Indexed(232), &theme, theme.foreground),
            RgbColor::new(8, 8, 8)
        );
        assert_eq!(
            resolve_terminal_color(TerminalColor::Indexed(255), &theme, theme.foreground),
            RgbColor::new(238, 238, 238)
        );
    }

    #[test]
    fn handles_inverse_dim_and_hidden_attributes() {
        let theme = sample_theme();
        let style = CellStyle {
            foreground: TerminalColor::Ansi(2),
            background: TerminalColor::Default,
            attributes: CellAttributes {
                dim: true,
                inverse: true,
                hidden: true,
                ..CellAttributes::default()
            },
        };

        let resolved = resolve_cell_colors(&style, &theme);
        assert_eq!(resolved.foreground, theme.background);
        assert_eq!(resolved.background, Some(theme.ansi[2]));
        assert!((resolved.foreground_opacity - 0.6).abs() < f64::EPSILON);
        assert!(!resolved.draw_text);
    }
}
