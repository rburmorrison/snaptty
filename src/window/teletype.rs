use crate::cli::{WindowMode, WindowTheme};
use crate::theme::{ColorTheme, ResolvedWindowMode, RgbColor};

use super::palette::{BLACK, WHITE, ensure_wcag_aa_contrast};
use super::types::{
    ControlAlignment, ShadowSpec, TeletypeBezelSpec, TitleAlignment, TitlebarLayout, WindowChrome,
    WindowChromeColors, WindowMetrics,
};

const TELETYPE_METRICS: WindowMetrics = WindowMetrics {
    corner_radius_pixels: 14.0,
    border_width_pixels: 1.25,
    titlebar_height_pixels: 42.0,
    titlebar_horizontal_padding_pixels: 112.0,
    content_padding_top_pixels: 12.0,
    content_padding_right_pixels: 27.0,
    content_padding_bottom_pixels: 25.0,
    content_padding_left_pixels: 27.0,
    minimum_width_pixels: 320.0,
};

const BEZEL_THICKNESS_PIXELS: f64 = 11.0;
const WELL_CORNER_RADIUS_PIXELS: f64 = 6.0;
const NAMEPLATE_MIN_WIDTH_PIXELS: f64 = 120.0;
const NAMEPLATE_MAX_WIDTH_PIXELS: f64 = 280.0;

struct ResolvedTeletypePalette {
    colors: WindowChromeColors,
    bezel: TeletypeBezelSpec,
}

pub(super) fn build_chrome(requested_mode: WindowMode, color_theme: &ColorTheme) -> WindowChrome {
    let resolved_mode = color_theme.resolve_window_mode(requested_mode);
    let natural_mode = color_theme.natural_window_mode();

    let resolved_palette = if resolved_mode == natural_mode {
        harmonized_palette(resolved_mode, color_theme)
    } else {
        neutral_fallback_palette(resolved_mode, color_theme.background)
    };

    let shadow = match resolved_mode {
        ResolvedWindowMode::Dark => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 16.0,
            blur_radius_pixels: 30.0,
            color: BLACK,
            opacity: 0.50,
        },
        ResolvedWindowMode::Light => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 14.0,
            blur_radius_pixels: 28.0,
            color: BLACK,
            opacity: 0.20,
        },
    };

    WindowChrome {
        theme: WindowTheme::Teletype,
        mode: resolved_mode,
        metrics: TELETYPE_METRICS,
        colors: resolved_palette.colors,
        titlebar: TitlebarLayout::TeletypeBezel(resolved_palette.bezel),
        title_alignment: TitleAlignment::Centered,
        control_alignment: ControlAlignment::None,
        controls: Vec::new(),
        shadow,
    }
}

fn harmonized_palette(
    mode: ResolvedWindowMode,
    color_theme: &ColorTheme,
) -> ResolvedTeletypePalette {
    match mode {
        ResolvedWindowMode::Dark => harmonized_dark_palette(color_theme),
        ResolvedWindowMode::Light => harmonized_light_palette(color_theme),
    }
}

fn harmonized_dark_palette(color_theme: &ColorTheme) -> ResolvedTeletypePalette {
    let chassis_bg = color_theme
        .background
        .blend(RgbColor::new(0xe8, 0xe4, 0xdc), 0.14);
    let border = chassis_bg.blend(WHITE, 0.18);
    let inner_highlight = chassis_bg.blend(WHITE, 0.24);
    let groove_color = chassis_bg.blend(BLACK, 0.48);
    let well_border_color = color_theme.background.blend(BLACK, 0.56);
    let nameplate_fill = chassis_bg.blend(BLACK, 0.22);
    let nameplate_border = chassis_bg.blend(WHITE, 0.14);
    let title_text = ensure_wcag_aa_contrast(
        color_theme.foreground.blend(nameplate_fill, 0.08),
        nameplate_fill,
        RgbColor::new(0xf0, 0xee, 0xe8),
    );
    let brand_text_color = ensure_wcag_aa_contrast(
        color_theme.foreground.blend(chassis_bg, 0.34),
        chassis_bg,
        RgbColor::new(0xe4, 0xe2, 0xdc),
    );
    let keycap_top_fill = nameplate_fill.blend(WHITE, 0.08);

    ResolvedTeletypePalette {
        colors: WindowChromeColors {
            titlebar_background: chassis_bg,
            titlebar_divider: well_border_color,
            title_text,
            border,
            inner_highlight: Some(inner_highlight),
            terminal_background: color_theme.background,
        },
        bezel: TeletypeBezelSpec {
            bezel_thickness_pixels: BEZEL_THICKNESS_PIXELS,
            well_corner_radius_pixels: WELL_CORNER_RADIUS_PIXELS,
            groove_color,
            led_color: color_theme.ansi[2],
            well_border_color,
            well_top_shadow_opacity: 0.40,
            nameplate_fill,
            nameplate_border,
            brand_text_color,
            keycap_base_fill: nameplate_fill,
            keycap_top_fill,
            keycap_top_stroke: inner_highlight,
            nameplate_min_width_pixels: NAMEPLATE_MIN_WIDTH_PIXELS,
            nameplate_max_width_pixels: NAMEPLATE_MAX_WIDTH_PIXELS,
            header_side_clearance_pixels: TELETYPE_METRICS.titlebar_horizontal_padding_pixels,
        },
    }
}

fn harmonized_light_palette(color_theme: &ColorTheme) -> ResolvedTeletypePalette {
    let chassis_bg = color_theme
        .background
        .blend(RgbColor::new(0x3a, 0x36, 0x30), 0.11);
    let border = chassis_bg.blend(BLACK, 0.22);
    let inner_highlight = chassis_bg.blend(WHITE, 0.55);
    let groove_color = chassis_bg.blend(BLACK, 0.28);
    let well_border_color = chassis_bg.blend(BLACK, 0.24);
    let nameplate_fill = chassis_bg.blend(WHITE, 0.38);
    let nameplate_border = chassis_bg.blend(BLACK, 0.18);
    let title_text = ensure_wcag_aa_contrast(
        color_theme.foreground.blend(nameplate_fill, 0.08),
        nameplate_fill,
        RgbColor::new(0x26, 0x26, 0x2a),
    );
    let brand_text_color = ensure_wcag_aa_contrast(
        color_theme.foreground.blend(chassis_bg, 0.34),
        chassis_bg,
        RgbColor::new(0x26, 0x26, 0x2a),
    );
    let keycap_base_fill = chassis_bg.blend(BLACK, 0.07);
    let keycap_top_fill = chassis_bg.blend(WHITE, 0.55);
    let keycap_top_stroke = chassis_bg.blend(BLACK, 0.30);

    ResolvedTeletypePalette {
        colors: WindowChromeColors {
            titlebar_background: chassis_bg,
            titlebar_divider: well_border_color,
            title_text,
            border,
            inner_highlight: Some(inner_highlight),
            terminal_background: color_theme.background,
        },
        bezel: TeletypeBezelSpec {
            bezel_thickness_pixels: BEZEL_THICKNESS_PIXELS,
            well_corner_radius_pixels: WELL_CORNER_RADIUS_PIXELS,
            groove_color,
            led_color: color_theme.ansi[2],
            well_border_color,
            well_top_shadow_opacity: 0.14,
            nameplate_fill,
            nameplate_border,
            brand_text_color,
            keycap_base_fill,
            keycap_top_fill,
            keycap_top_stroke,
            nameplate_min_width_pixels: NAMEPLATE_MIN_WIDTH_PIXELS,
            nameplate_max_width_pixels: NAMEPLATE_MAX_WIDTH_PIXELS,
            header_side_clearance_pixels: TELETYPE_METRICS.titlebar_horizontal_padding_pixels,
        },
    }
}

const fn neutral_fallback_palette(
    mode: ResolvedWindowMode,
    terminal_background: RgbColor,
) -> ResolvedTeletypePalette {
    match mode {
        ResolvedWindowMode::Dark => ResolvedTeletypePalette {
            colors: WindowChromeColors {
                titlebar_background: RgbColor::new(0x3a, 0x39, 0x36),
                titlebar_divider: RgbColor::new(0x16, 0x15, 0x14),
                title_text: RgbColor::new(0xec, 0xea, 0xe4),
                border: RgbColor::new(0x5c, 0x5b, 0x58),
                inner_highlight: Some(RgbColor::new(0x69, 0x68, 0x65)),
                terminal_background,
            },
            bezel: TeletypeBezelSpec {
                bezel_thickness_pixels: BEZEL_THICKNESS_PIXELS,
                well_corner_radius_pixels: WELL_CORNER_RADIUS_PIXELS,
                groove_color: RgbColor::new(0x1e, 0x1d, 0x1c),
                led_color: RgbColor::new(0x8e, 0xc0, 0x7c),
                well_border_color: RgbColor::new(0x16, 0x15, 0x14),
                well_top_shadow_opacity: 0.40,
                nameplate_fill: RgbColor::new(0x2d, 0x2c, 0x2a),
                nameplate_border: RgbColor::new(0x55, 0x54, 0x51),
                brand_text_color: RgbColor::new(0xd4, 0xd2, 0xcc),
                keycap_base_fill: RgbColor::new(0x2d, 0x2c, 0x2a),
                keycap_top_fill: RgbColor::new(0x3e, 0x3d, 0x3b),
                keycap_top_stroke: RgbColor::new(0x69, 0x68, 0x65),
                nameplate_min_width_pixels: NAMEPLATE_MIN_WIDTH_PIXELS,
                nameplate_max_width_pixels: NAMEPLATE_MAX_WIDTH_PIXELS,
                header_side_clearance_pixels: TELETYPE_METRICS.titlebar_horizontal_padding_pixels,
            },
        },
        ResolvedWindowMode::Light => ResolvedTeletypePalette {
            colors: WindowChromeColors {
                titlebar_background: RgbColor::new(0xdc, 0xd9, 0xd5),
                titlebar_divider: RgbColor::new(0xa8, 0xa5, 0xa2),
                title_text: RgbColor::new(0x26, 0x26, 0x2a),
                border: RgbColor::new(0xab, 0xa8, 0xa5),
                inner_highlight: Some(RgbColor::new(0xef, 0xee, 0xec)),
                terminal_background,
            },
            bezel: TeletypeBezelSpec {
                bezel_thickness_pixels: BEZEL_THICKNESS_PIXELS,
                well_corner_radius_pixels: WELL_CORNER_RADIUS_PIXELS,
                groove_color: RgbColor::new(0x9e, 0x9c, 0x99),
                led_color: RgbColor::new(0x40, 0xa0, 0x2b),
                well_border_color: RgbColor::new(0xa8, 0xa5, 0xa2),
                well_top_shadow_opacity: 0.14,
                nameplate_fill: RgbColor::new(0xe9, 0xe7, 0xe4),
                nameplate_border: RgbColor::new(0xb5, 0xb2, 0xaf),
                brand_text_color: RgbColor::new(0x26, 0x26, 0x2a),
                keycap_base_fill: RgbColor::new(0xcd, 0xca, 0xc6),
                keycap_top_fill: RgbColor::new(0xef, 0xee, 0xec),
                keycap_top_stroke: RgbColor::new(0x9a, 0x98, 0x95),
                nameplate_min_width_pixels: NAMEPLATE_MIN_WIDTH_PIXELS,
                nameplate_max_width_pixels: NAMEPLATE_MAX_WIDTH_PIXELS,
                header_side_clearance_pixels: TELETYPE_METRICS.titlebar_horizontal_padding_pixels,
            },
        },
    }
}
