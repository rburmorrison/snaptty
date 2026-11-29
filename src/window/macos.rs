use crate::cli::{WindowMode, WindowTheme};
use crate::theme::{ColorTheme, ResolvedWindowMode, RgbColor};

use super::palette::{BLACK, WHITE, ensure_wcag_aa_contrast, matching_tab_bar_background};
use super::types::{
    ControlAlignment, ShadowSpec, TitleAlignment, TitlebarLayout, WindowChrome, WindowChromeColors,
    WindowControlShape, WindowMetrics,
};

const MACOS_METRICS: WindowMetrics = WindowMetrics {
    corner_radius_pixels: 10.0,
    border_width_pixels: 1.0,
    titlebar_height_pixels: 36.0,
    titlebar_horizontal_padding_pixels: 76.0,
    content_padding_top_pixels: 12.0,
    content_padding_right_pixels: 16.0,
    content_padding_bottom_pixels: 16.0,
    content_padding_left_pixels: 16.0,
    minimum_width_pixels: 260.0,
};

const TRAFFIC_LIGHT_CENTER_Y_PIXELS: f64 = 18.0;
const TRAFFIC_LIGHT_RADIUS_PIXELS: f64 = 6.0;
const TRAFFIC_LIGHT_STROKE_WIDTH_PIXELS: f64 = 0.75;

pub(super) fn build_chrome(requested_mode: WindowMode, color_theme: &ColorTheme) -> WindowChrome {
    let resolved_mode = color_theme.resolve_window_mode(requested_mode);
    let natural_mode = color_theme.natural_window_mode();

    let colors = if resolved_mode == natural_mode {
        harmonized_palette(resolved_mode, color_theme)
    } else {
        neutral_fallback_palette(resolved_mode, color_theme.background)
    };

    let controls = traffic_light_controls(resolved_mode);

    let shadow = match resolved_mode {
        ResolvedWindowMode::Dark => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 14.0,
            blur_radius_pixels: 28.0,
            color: BLACK,
            opacity: 0.48,
        },
        ResolvedWindowMode::Light => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 12.0,
            blur_radius_pixels: 24.0,
            color: BLACK,
            opacity: 0.20,
        },
    };

    WindowChrome {
        theme: WindowTheme::Macos,
        mode: resolved_mode,
        metrics: MACOS_METRICS,
        colors,
        titlebar: TitlebarLayout::Standard {
            title_font_weight: 600,
            title_horizontal_clearance_pixels: MACOS_METRICS.titlebar_horizontal_padding_pixels,
        },
        title_alignment: TitleAlignment::Centered,
        control_alignment: ControlAlignment::Left,
        controls,
        shadow,
    }
}

fn harmonized_palette(mode: ResolvedWindowMode, color_theme: &ColorTheme) -> WindowChromeColors {
    match mode {
        ResolvedWindowMode::Dark => {
            let titlebar_background = matching_tab_bar_background(color_theme, mode)
                .unwrap_or_else(|| color_theme.background.blend(WHITE, 0.09));
            let titlebar_divider = titlebar_background.blend(BLACK, 0.35);
            let border = titlebar_background.blend(WHITE, 0.18);
            let title_text = ensure_wcag_aa_contrast(
                color_theme.foreground.blend(titlebar_background, 0.20),
                titlebar_background,
                RgbColor::new(0xd8, 0xd8, 0xdc),
            );
            let inner_highlight = Some(titlebar_background.blend(WHITE, 0.12));

            WindowChromeColors {
                titlebar_background,
                titlebar_divider,
                title_text,
                border,
                inner_highlight,
                terminal_background: color_theme.background,
            }
        }
        ResolvedWindowMode::Light => {
            let titlebar_background = matching_tab_bar_background(color_theme, mode)
                .unwrap_or_else(|| color_theme.background.blend(BLACK, 0.06));
            let titlebar_divider = titlebar_background.blend(BLACK, 0.12);
            let border = titlebar_background.blend(BLACK, 0.18);
            let title_text = ensure_wcag_aa_contrast(
                color_theme.foreground.blend(titlebar_background, 0.20),
                titlebar_background,
                RgbColor::new(0x3a, 0x3a, 0x3c),
            );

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
            titlebar_background: RgbColor::new(0x2b, 0x2b, 0x2e),
            titlebar_divider: RgbColor::new(0x1a, 0x1a, 0x1d),
            title_text: RgbColor::new(0xd4, 0xd4, 0xd8),
            border: RgbColor::new(0x46, 0x46, 0x4a),
            inner_highlight: Some(RgbColor::new(0x3e, 0x3e, 0x42)),
            terminal_background,
        },
        ResolvedWindowMode::Light => WindowChromeColors {
            titlebar_background: RgbColor::new(0xe8, 0xe8, 0xea),
            titlebar_divider: RgbColor::new(0xd0, 0xd0, 0xd4),
            title_text: RgbColor::new(0x3a, 0x3a, 0x3c),
            border: RgbColor::new(0xc2, 0xc2, 0xc6),
            inner_highlight: None,
            terminal_background,
        },
    }
}

fn traffic_light_controls(mode: ResolvedWindowMode) -> Vec<WindowControlShape> {
    let (close_stroke, minimize_stroke, maximize_stroke) = match mode {
        ResolvedWindowMode::Dark => (
            RgbColor::new(0xd6, 0x45, 0x3d),
            RgbColor::new(0xd4, 0x98, 0x20),
            RgbColor::new(0x1f, 0xa3, 0x32),
        ),
        ResolvedWindowMode::Light => (
            RgbColor::new(0xe0, 0x44, 0x3e),
            RgbColor::new(0xde, 0xa1, 0x23),
            RgbColor::new(0x1a, 0xab, 0x29),
        ),
    };

    vec![
        WindowControlShape::Circle {
            center_x_pixels: 20.0,
            center_y_pixels: TRAFFIC_LIGHT_CENTER_Y_PIXELS,
            radius_pixels: TRAFFIC_LIGHT_RADIUS_PIXELS,
            fill: RgbColor::new(0xff, 0x5f, 0x57),
            stroke: Some(close_stroke),
            stroke_width_pixels: TRAFFIC_LIGHT_STROKE_WIDTH_PIXELS,
        },
        WindowControlShape::Circle {
            center_x_pixels: 40.0,
            center_y_pixels: TRAFFIC_LIGHT_CENTER_Y_PIXELS,
            radius_pixels: TRAFFIC_LIGHT_RADIUS_PIXELS,
            fill: RgbColor::new(0xfe, 0xbc, 0x2e),
            stroke: Some(minimize_stroke),
            stroke_width_pixels: TRAFFIC_LIGHT_STROKE_WIDTH_PIXELS,
        },
        WindowControlShape::Circle {
            center_x_pixels: 60.0,
            center_y_pixels: TRAFFIC_LIGHT_CENTER_Y_PIXELS,
            radius_pixels: TRAFFIC_LIGHT_RADIUS_PIXELS,
            fill: RgbColor::new(0x28, 0xc8, 0x40),
            stroke: Some(maximize_stroke),
            stroke_width_pixels: TRAFFIC_LIGHT_STROKE_WIDTH_PIXELS,
        },
    ]
}
