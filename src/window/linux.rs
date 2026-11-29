use crate::cli::{WindowMode, WindowTheme};
use crate::theme::{ColorTheme, ResolvedWindowMode, RgbColor};

use super::palette::{BLACK, WHITE, ensure_wcag_aa_contrast, matching_tab_bar_background};
use super::types::{
    ControlAlignment, ControlHorizontalAnchor, ShadowSpec, TitleAlignment, TitlebarLayout,
    WindowChrome, WindowChromeColors, WindowControlGlyph, WindowControlShape, WindowMetrics,
};

const LINUX_METRICS: WindowMetrics = WindowMetrics {
    corner_radius_pixels: 12.0,
    border_width_pixels: 1.0,
    titlebar_height_pixels: 42.0,
    titlebar_horizontal_padding_pixels: 104.0,
    content_padding_top_pixels: 12.0,
    content_padding_right_pixels: 16.0,
    content_padding_bottom_pixels: 16.0,
    content_padding_left_pixels: 16.0,
    minimum_width_pixels: 280.0,
};

const HEADERBAR_BUTTON_CENTER_Y_PIXELS: f64 = 21.0;
const HEADERBAR_BUTTON_RADIUS_PIXELS: f64 = 11.5;

struct ResolvedLinuxPalette {
    colors: WindowChromeColors,
    button_background: RgbColor,
    button_icon: RgbColor,
}

pub(super) fn build_chrome(requested_mode: WindowMode, color_theme: &ColorTheme) -> WindowChrome {
    let resolved_mode = color_theme.resolve_window_mode(requested_mode);
    let natural_mode = color_theme.natural_window_mode();

    let resolved_palette = if resolved_mode == natural_mode {
        harmonized_palette(resolved_mode, color_theme)
    } else {
        neutral_fallback_palette(resolved_mode, color_theme.background)
    };

    let controls = headerbar_controls(
        resolved_palette.button_background,
        resolved_palette.button_icon,
    );

    let shadow = match resolved_mode {
        ResolvedWindowMode::Dark => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 12.0,
            blur_radius_pixels: 26.0,
            color: BLACK,
            opacity: 0.45,
        },
        ResolvedWindowMode::Light => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 8.0,
            blur_radius_pixels: 20.0,
            color: BLACK,
            opacity: 0.18,
        },
    };

    WindowChrome {
        theme: WindowTheme::Linux,
        mode: resolved_mode,
        metrics: LINUX_METRICS,
        colors: resolved_palette.colors,
        titlebar: TitlebarLayout::Standard {
            title_font_weight: 700,
            title_horizontal_clearance_pixels: LINUX_METRICS.titlebar_horizontal_padding_pixels,
        },
        title_alignment: TitleAlignment::Centered,
        control_alignment: ControlAlignment::Right,
        controls,
        shadow,
    }
}

fn harmonized_palette(mode: ResolvedWindowMode, color_theme: &ColorTheme) -> ResolvedLinuxPalette {
    match mode {
        ResolvedWindowMode::Dark => {
            let titlebar_background = matching_tab_bar_background(color_theme, mode).map_or_else(
                || color_theme.background.blend(WHITE, 0.10),
                |tab_bg| tab_bg.blend(WHITE, 0.05),
            );
            let titlebar_divider = titlebar_background.blend(BLACK, 0.32);
            let border = titlebar_background.blend(WHITE, 0.16);
            let title_text = ensure_wcag_aa_contrast(
                color_theme.foreground.blend(titlebar_background, 0.10),
                titlebar_background,
                RgbColor::new(0xf0, 0xf0, 0xf2),
            );
            let button_background = titlebar_background.blend(WHITE, 0.10);
            let button_icon = ensure_wcag_aa_contrast(
                title_text.blend(titlebar_background, 0.10),
                button_background,
                RgbColor::new(0xe6, 0xe6, 0xe8),
            );

            ResolvedLinuxPalette {
                colors: WindowChromeColors {
                    titlebar_background,
                    titlebar_divider,
                    title_text,
                    border,
                    inner_highlight: None,
                    terminal_background: color_theme.background,
                },
                button_background,
                button_icon,
            }
        }
        ResolvedWindowMode::Light => {
            let titlebar_background = matching_tab_bar_background(color_theme, mode).map_or_else(
                || color_theme.background.blend(BLACK, 0.07),
                |tab_bg| tab_bg.blend(BLACK, 0.02),
            );
            let titlebar_divider = titlebar_background.blend(BLACK, 0.12);
            let border = titlebar_background.blend(BLACK, 0.16);
            let title_text = ensure_wcag_aa_contrast(
                color_theme.foreground.blend(titlebar_background, 0.10),
                titlebar_background,
                RgbColor::new(0x2e, 0x34, 0x36),
            );
            let button_background = titlebar_background.blend(BLACK, 0.08);
            let button_icon = ensure_wcag_aa_contrast(
                title_text.blend(titlebar_background, 0.10),
                button_background,
                RgbColor::new(0x2e, 0x34, 0x36),
            );

            ResolvedLinuxPalette {
                colors: WindowChromeColors {
                    titlebar_background,
                    titlebar_divider,
                    title_text,
                    border,
                    inner_highlight: None,
                    terminal_background: color_theme.background,
                },
                button_background,
                button_icon,
            }
        }
    }
}

const fn neutral_fallback_palette(
    mode: ResolvedWindowMode,
    terminal_background: RgbColor,
) -> ResolvedLinuxPalette {
    match mode {
        ResolvedWindowMode::Dark => ResolvedLinuxPalette {
            colors: WindowChromeColors {
                titlebar_background: RgbColor::new(0x30, 0x30, 0x30),
                titlebar_divider: RgbColor::new(0x1f, 0x1f, 0x1f),
                title_text: RgbColor::new(0xf2, 0xf2, 0xf2),
                border: RgbColor::new(0x45, 0x45, 0x45),
                inner_highlight: None,
                terminal_background,
            },
            button_background: RgbColor::new(0x42, 0x42, 0x42),
            button_icon: RgbColor::new(0xe6, 0xe6, 0xe6),
        },
        ResolvedWindowMode::Light => ResolvedLinuxPalette {
            colors: WindowChromeColors {
                titlebar_background: RgbColor::new(0xeb, 0xeb, 0xeb),
                titlebar_divider: RgbColor::new(0xd5, 0xd5, 0xd5),
                title_text: RgbColor::new(0x2e, 0x34, 0x36),
                border: RgbColor::new(0xc8, 0xc8, 0xc8),
                inner_highlight: None,
                terminal_background,
            },
            button_background: RgbColor::new(0xda, 0xda, 0xda),
            button_icon: RgbColor::new(0x2e, 0x34, 0x36),
        },
    }
}

fn headerbar_controls(background: RgbColor, glyph_color: RgbColor) -> Vec<WindowControlShape> {
    vec![
        WindowControlShape::CircularIconButton {
            anchor: ControlHorizontalAnchor::RightEdge,
            center_x_offset_pixels: 82.0,
            center_y_pixels: HEADERBAR_BUTTON_CENTER_Y_PIXELS,
            radius_pixels: HEADERBAR_BUTTON_RADIUS_PIXELS,
            background,
            glyph: WindowControlGlyph::Minimize,
            glyph_color,
        },
        WindowControlShape::CircularIconButton {
            anchor: ControlHorizontalAnchor::RightEdge,
            center_x_offset_pixels: 52.0,
            center_y_pixels: HEADERBAR_BUTTON_CENTER_Y_PIXELS,
            radius_pixels: HEADERBAR_BUTTON_RADIUS_PIXELS,
            background,
            glyph: WindowControlGlyph::Maximize,
            glyph_color,
        },
        WindowControlShape::CircularIconButton {
            anchor: ControlHorizontalAnchor::RightEdge,
            center_x_offset_pixels: 22.0,
            center_y_pixels: HEADERBAR_BUTTON_CENTER_Y_PIXELS,
            radius_pixels: HEADERBAR_BUTTON_RADIUS_PIXELS,
            background,
            glyph: WindowControlGlyph::Close,
            glyph_color,
        },
    ]
}
