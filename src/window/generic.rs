use crate::cli::{WindowMode, WindowTheme};
use crate::theme::{ColorTheme, ResolvedWindowMode, RgbColor};

use super::palette::{BLACK, WHITE, matching_tab_bar_background};
use super::types::{
    ControlAlignment, ShadowSpec, TitleAlignment, TitlebarLayout, WindowChrome, WindowChromeColors,
    WindowMetrics,
};

const GENERIC_METRICS: WindowMetrics = WindowMetrics {
    corner_radius_pixels: 10.0,
    border_width_pixels: 1.0,
    titlebar_height_pixels: 36.0,
    titlebar_horizontal_padding_pixels: 14.0,
    content_padding_top_pixels: 12.0,
    content_padding_right_pixels: 16.0,
    content_padding_bottom_pixels: 16.0,
    content_padding_left_pixels: 16.0,
    minimum_width_pixels: 240.0,
};

pub(super) fn build_chrome(requested_mode: WindowMode, color_theme: &ColorTheme) -> WindowChrome {
    let resolved_mode = color_theme.resolve_window_mode(requested_mode);
    let natural_mode = color_theme.natural_window_mode();

    let colors = if resolved_mode == natural_mode {
        harmonized_palette(resolved_mode, color_theme)
    } else {
        neutral_fallback_palette(resolved_mode, color_theme.background)
    };

    let shadow = match resolved_mode {
        ResolvedWindowMode::Dark => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 12.0,
            blur_radius_pixels: 24.0,
            color: BLACK,
            opacity: 0.45,
        },
        ResolvedWindowMode::Light => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 10.0,
            blur_radius_pixels: 20.0,
            color: BLACK,
            opacity: 0.18,
        },
    };

    WindowChrome {
        theme: WindowTheme::Generic,
        mode: resolved_mode,
        metrics: GENERIC_METRICS,
        colors,
        titlebar: TitlebarLayout::Standard {
            title_font_weight: 500,
            title_horizontal_clearance_pixels: GENERIC_METRICS.titlebar_horizontal_padding_pixels,
        },
        title_alignment: TitleAlignment::Centered,
        control_alignment: ControlAlignment::None,
        controls: Vec::new(),
        shadow,
    }
}

fn harmonized_palette(mode: ResolvedWindowMode, color_theme: &ColorTheme) -> WindowChromeColors {
    match mode {
        ResolvedWindowMode::Dark => {
            let titlebar_background = matching_tab_bar_background(color_theme, mode)
                .unwrap_or_else(|| color_theme.background.blend(WHITE, 0.08));
            let titlebar_divider = titlebar_background.blend(WHITE, 0.10);
            let border = color_theme.chrome_accents.active_border_color.map_or_else(
                || titlebar_background.blend(WHITE, 0.14),
                |accent| titlebar_background.blend(accent, 0.45),
            );
            let title_text = color_theme.foreground.blend(titlebar_background, 0.22);

            WindowChromeColors {
                titlebar_background,
                titlebar_divider,
                title_text,
                border,
                inner_highlight: None,
                terminal_background: color_theme.background,
            }
        }
        ResolvedWindowMode::Light => {
            let titlebar_background = matching_tab_bar_background(color_theme, mode)
                .unwrap_or_else(|| color_theme.background.blend(BLACK, 0.06));
            let titlebar_divider = titlebar_background.blend(BLACK, 0.10);
            let border = color_theme.chrome_accents.active_border_color.map_or_else(
                || titlebar_background.blend(BLACK, 0.14),
                |accent| titlebar_background.blend(accent, 0.45),
            );
            let title_text = color_theme.foreground.blend(titlebar_background, 0.22);

            WindowChromeColors {
                titlebar_background,
                titlebar_divider,
                title_text,
                border,
                inner_highlight: None,
                terminal_background: color_theme.background,
            }
        }
    }
}

const fn neutral_fallback_palette(
    mode: ResolvedWindowMode,
    terminal_background: RgbColor,
) -> WindowChromeColors {
    match mode {
        ResolvedWindowMode::Dark => WindowChromeColors {
            titlebar_background: RgbColor::new(0x1e, 0x1e, 0x22),
            titlebar_divider: RgbColor::new(0x2e, 0x2e, 0x34),
            title_text: RgbColor::new(0xc8, 0xc8, 0xd0),
            border: RgbColor::new(0x38, 0x38, 0x40),
            inner_highlight: None,
            terminal_background,
        },
        ResolvedWindowMode::Light => WindowChromeColors {
            titlebar_background: RgbColor::new(0xec, 0xec, 0xef),
            titlebar_divider: RgbColor::new(0xd8, 0xd8, 0xde),
            title_text: RgbColor::new(0x3a, 0x3a, 0x42),
            border: RgbColor::new(0xc8, 0xc8, 0xd0),
            inner_highlight: None,
            terminal_background,
        },
    }
}
