use crate::cli::{WindowMode, WindowTheme};
use crate::theme::{ColorTheme, ResolvedWindowMode, RgbColor};

use super::palette::{BLACK, WHITE, ensure_wcag_aa_contrast};
use super::types::{
    ControlAlignment, ControlHorizontalAnchor, ShadowSpec, TitleAlignment, TitlebarLayout,
    WindowChrome, WindowChromeColors, WindowControlGlyph, WindowControlShape, WindowMetrics,
    WindowsTabStripSpec,
};

const WINDOWS_METRICS: WindowMetrics = WindowMetrics {
    corner_radius_pixels: 8.0,
    border_width_pixels: 1.0,
    titlebar_height_pixels: 38.0,
    titlebar_horizontal_padding_pixels: 14.0,
    content_padding_top_pixels: 12.0,
    content_padding_right_pixels: 16.0,
    content_padding_bottom_pixels: 16.0,
    content_padding_left_pixels: 16.0,
    minimum_width_pixels: 320.0,
};

const CAPTION_BUTTON_CENTER_Y_PIXELS: f64 = 19.0;

struct ResolvedWindowsPalette {
    colors: WindowChromeColors,
    tab_strip: WindowsTabStripSpec,
    icon_color: RgbColor,
}

pub(super) fn build_chrome(requested_mode: WindowMode, color_theme: &ColorTheme) -> WindowChrome {
    let resolved_mode = color_theme.resolve_window_mode(requested_mode);
    let natural_mode = color_theme.natural_window_mode();

    let resolved_palette = if resolved_mode == natural_mode {
        harmonized_palette(resolved_mode, color_theme)
    } else {
        neutral_fallback_palette(resolved_mode, color_theme.background)
    };

    let controls = caption_controls(resolved_palette.icon_color);

    let shadow = match resolved_mode {
        ResolvedWindowMode::Dark => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 10.0,
            blur_radius_pixels: 22.0,
            color: BLACK,
            opacity: 0.42,
        },
        ResolvedWindowMode::Light => ShadowSpec {
            offset_x_pixels: 0.0,
            offset_y_pixels: 8.0,
            blur_radius_pixels: 18.0,
            color: BLACK,
            opacity: 0.16,
        },
    };

    WindowChrome {
        theme: WindowTheme::Windows,
        mode: resolved_mode,
        metrics: WINDOWS_METRICS,
        colors: resolved_palette.colors,
        titlebar: TitlebarLayout::WindowsTabStrip(resolved_palette.tab_strip),
        title_alignment: TitleAlignment::Left,
        control_alignment: ControlAlignment::Right,
        controls,
        shadow,
    }
}

fn harmonized_palette(
    mode: ResolvedWindowMode,
    color_theme: &ColorTheme,
) -> ResolvedWindowsPalette {
    match mode {
        ResolvedWindowMode::Dark => {
            // Windows Terminal dark mode keeps the tab strip noticeably lighter than the active tab.
            let strip_lift = if color_theme.background.relative_luminance() < 0.01 {
                0.18
            } else {
                0.13
            };
            let titlebar_background = color_theme.background.blend(WHITE, strip_lift);
            let tab_background = color_theme.background;
            let titlebar_divider = titlebar_background.blend(BLACK, 0.22);
            let tab_border = titlebar_background.blend(WHITE, 0.06);
            let border = color_theme.chrome_accents.active_border_color.map_or_else(
                || titlebar_background.blend(WHITE, 0.16),
                |accent| titlebar_background.blend(accent, 0.35),
            );
            let tab_text = ensure_wcag_aa_contrast(
                color_theme.foreground,
                tab_background,
                RgbColor::new(0xf0, 0xf0, 0xf0),
            );
            let icon_color = ensure_wcag_aa_contrast(
                color_theme.foreground.blend(titlebar_background, 0.15),
                titlebar_background,
                RgbColor::new(0xe6, 0xe6, 0xe6),
            );
            let strip_accessory_color = ensure_wcag_aa_contrast(
                icon_color.blend(titlebar_background, 0.18),
                titlebar_background,
                icon_color,
            );

            build_resolved_palette(
                mode,
                titlebar_background,
                titlebar_divider,
                border,
                tab_background,
                tab_border,
                tab_text,
                icon_color,
                strip_accessory_color,
                color_theme.background,
            )
        }
        ResolvedWindowMode::Light => {
            // Windows Terminal light mode keeps the tab strip noticeably darker than the active tab.
            let titlebar_background = color_theme.background.blend(BLACK, 0.13);
            let tab_background = color_theme.background;
            let titlebar_divider = titlebar_background.blend(BLACK, 0.12);
            let tab_border = titlebar_background.blend(BLACK, 0.10);
            let border = color_theme.chrome_accents.active_border_color.map_or_else(
                || titlebar_background.blend(BLACK, 0.18),
                |accent| titlebar_background.blend(accent, 0.35),
            );
            let tab_text = ensure_wcag_aa_contrast(
                color_theme.foreground,
                tab_background,
                RgbColor::new(0x1a, 0x1a, 0x1a),
            );
            let icon_color = ensure_wcag_aa_contrast(
                color_theme.foreground.blend(titlebar_background, 0.15),
                titlebar_background,
                RgbColor::new(0x22, 0x22, 0x22),
            );
            let strip_accessory_color = ensure_wcag_aa_contrast(
                icon_color.blend(titlebar_background, 0.18),
                titlebar_background,
                icon_color,
            );

            build_resolved_palette(
                mode,
                titlebar_background,
                titlebar_divider,
                border,
                tab_background,
                tab_border,
                tab_text,
                icon_color,
                strip_accessory_color,
                color_theme.background,
            )
        }
    }
}

const fn neutral_fallback_palette(
    mode: ResolvedWindowMode,
    terminal_background: RgbColor,
) -> ResolvedWindowsPalette {
    match mode {
        ResolvedWindowMode::Dark => build_resolved_palette(
            mode,
            RgbColor::new(0x2c, 0x2c, 0x2c),
            RgbColor::new(0x20, 0x20, 0x20),
            RgbColor::new(0x44, 0x44, 0x44),
            RgbColor::new(0x0c, 0x0c, 0x0c),
            RgbColor::new(0x3a, 0x3a, 0x3a),
            RgbColor::new(0xf0, 0xf0, 0xf0),
            RgbColor::new(0xe6, 0xe6, 0xe6),
            RgbColor::new(0xb0, 0xb0, 0xb0),
            terminal_background,
        ),
        ResolvedWindowMode::Light => build_resolved_palette(
            mode,
            RgbColor::new(0xda, 0xda, 0xda),
            RgbColor::new(0xcc, 0xcc, 0xcc),
            RgbColor::new(0xbe, 0xbe, 0xbe),
            RgbColor::new(0xff, 0xff, 0xff),
            RgbColor::new(0xc4, 0xc4, 0xc4),
            RgbColor::new(0x1a, 0x1a, 0x1a),
            RgbColor::new(0x22, 0x22, 0x22),
            RgbColor::new(0x55, 0x55, 0x55),
            terminal_background,
        ),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "helper assembles resolved Windows chrome colors and tab strip spec without duplicating geometry constants"
)]
const fn build_resolved_palette(
    mode: ResolvedWindowMode,
    titlebar_background: RgbColor,
    titlebar_divider: RgbColor,
    border: RgbColor,
    tab_background: RgbColor,
    tab_border: RgbColor,
    tab_text: RgbColor,
    icon_color: RgbColor,
    strip_accessory_color: RgbColor,
    terminal_background: RgbColor,
) -> ResolvedWindowsPalette {
    let (badge_background, badge_border) = match mode {
        ResolvedWindowMode::Dark => (
            RgbColor::new(0x2b, 0x2d, 0x36),
            RgbColor::new(0x45, 0x48, 0x54),
        ),
        ResolvedWindowMode::Light => (
            RgbColor::new(0x26, 0x28, 0x30),
            RgbColor::new(0x1a, 0x1c, 0x22),
        ),
    };

    ResolvedWindowsPalette {
        colors: WindowChromeColors {
            titlebar_background,
            titlebar_divider,
            title_text: tab_text,
            border,
            inner_highlight: None,
            terminal_background,
        },
        tab_strip: WindowsTabStripSpec {
            tab_background,
            tab_border,
            tab_text,
            badge_background,
            badge_border,
            badge_glyph: WHITE,
            strip_accessory_color,
            tab_left_inset_pixels: 8.0,
            tab_top_inset_pixels: 6.0,
            tab_corner_radius_pixels: 5.0,
            tab_min_width_pixels: 160.0,
            tab_max_width_pixels: 380.0,
            right_strip_reserve_pixels: 224.0,
            caption_controls_width_pixels: 132.0,
        },
        icon_color,
    }
}

fn caption_controls(glyph_color: RgbColor) -> Vec<WindowControlShape> {
    vec![
        WindowControlShape::FlatIconButton {
            anchor: ControlHorizontalAnchor::RightEdge,
            center_x_offset_pixels: 110.0,
            center_y_pixels: CAPTION_BUTTON_CENTER_Y_PIXELS,
            glyph: WindowControlGlyph::Minimize,
            glyph_color,
        },
        WindowControlShape::FlatIconButton {
            anchor: ControlHorizontalAnchor::RightEdge,
            center_x_offset_pixels: 66.0,
            center_y_pixels: CAPTION_BUTTON_CENTER_Y_PIXELS,
            glyph: WindowControlGlyph::Maximize,
            glyph_color,
        },
        WindowControlShape::FlatIconButton {
            anchor: ControlHorizontalAnchor::RightEdge,
            center_x_offset_pixels: 22.0,
            center_y_pixels: CAPTION_BUTTON_CENTER_Y_PIXELS,
            glyph: WindowControlGlyph::Close,
            glyph_color,
        },
    ]
}
