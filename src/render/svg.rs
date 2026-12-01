use std::fmt::Write as _;

use unicode_width::{UnicodeWidthChar as _, UnicodeWidthStr as _};

use crate::background::{CanvasLayout, CanvasStyle, ResolvedBackdrop, RgbaColor};
use crate::terminal::{PositionedCell, TerminalDocument};
use crate::theme::{ColorTheme, RgbColor};
use crate::window::{
    ControlAlignment, ControlHorizontalAnchor, ShadowSpec, TeletypeBezelSpec, TitleAlignment,
    TitlebarLayout, WindowChrome, WindowControlGlyph, WindowControlShape, WindowFrameLayout,
    WindowsTabStripSpec,
};

use super::box_drawing::{BoxDrawingBatch, box_or_block_char};
use super::color::{ResolvedCellColors, resolve_cell_colors};
use super::types::{CellMetrics, RasterShadowPlan, RenderedSvg, SvgFontStack};

const TITLE_SIZE_SCALE: f64 = 0.9;
const TITLE_CHAR_WIDTH_RATIO: f64 = 0.60;
const TITLE_MIN_SIZE_PIXELS: f64 = 11.0;
const TITLE_MAX_SIZE_PIXELS: f64 = 14.0;
const TRUNCATION_FOOTER_BLEND: f64 = 0.45;

/// Renders a [`TerminalDocument`] and styling configuration into a deterministic standalone SVG
/// document.
#[must_use]
pub fn build_svg(
    document: &TerminalDocument,
    theme: &ColorTheme,
    chrome: &WindowChrome,
    canvas_style: &CanvasStyle,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
) -> RenderedSvg {
    let viewport_width = f64::from(document.columns) * metrics.cell_width_pixels;
    let viewport_height = usize_to_f64(document.total_rows()) * metrics.cell_height_pixels;

    let frame = chrome.layout_for_viewport(viewport_width, viewport_height);
    let canvas = canvas_style.layout_for_frame(frame);

    let mut xml = String::with_capacity(8192);
    let width_str = fmt_num(canvas.canvas_width_pixels);
    let height_str = fmt_num(canvas.canvas_height_pixels);
    let _ = writeln!(
        xml,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width_str}\" height=\"{height_str}\" viewBox=\"0 0 {width_str} {height_str}\">"
    );

    emit_defs(&mut xml, &canvas, chrome, frame);
    emit_canvas_backdrop(&mut xml, &canvas);
    emit_window_shadow(&mut xml, &canvas, chrome, frame);
    let window_group_byte_offset = xml.len();
    emit_clipped_window(
        &mut xml, document, theme, chrome, frame, &canvas, metrics, font_stack,
    );
    emit_window_border(&mut xml, chrome, frame, &canvas);

    xml.push_str("</svg>\n");

    let raster_shadow_plan = canvas.shadow.map(|shadow| RasterShadowPlan {
        backdrop: canvas.backdrop,
        shadow,
        window_origin_x_pixels: canvas.window_origin_x_pixels,
        window_origin_y_pixels: canvas.window_origin_y_pixels,
        frame_width_pixels: frame.frame_width_pixels,
        frame_height_pixels: frame.frame_height_pixels,
        corner_radius_pixels: chrome.metrics.corner_radius_pixels,
        window_group_byte_offset,
    });

    RenderedSvg {
        xml,
        width_pixels: canvas.canvas_width_pixels,
        height_pixels: canvas.canvas_height_pixels,
        raster_shadow_plan,
    }
}

/// Builds a stripped SVG containing only the `<clipPath>` definition and window foreground
/// elements so PNG rasterization can paint the backdrop and drop shadow natively.
pub fn build_window_only_svg(svg: &RenderedSvg, plan: &RasterShadowPlan) -> String {
    let width_str = fmt_num(svg.width_pixels);
    let height_str = fmt_num(svg.height_pixels);
    let radius = fmt_num(plan.corner_radius_pixels);
    let remainder = &svg.xml[plan.window_group_byte_offset..];

    let mut window_svg = String::with_capacity(256 + remainder.len());
    let _ = writeln!(
        window_svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width_str}\" height=\"{height_str}\" viewBox=\"0 0 {width_str} {height_str}\">"
    );
    let _ = writeln!(
        window_svg,
        "  <defs>\n    <clipPath id=\"window-clip\">\n      <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{radius}\" ry=\"{radius}\"/>\n    </clipPath>\n  </defs>",
        fmt_num(plan.window_origin_x_pixels),
        fmt_num(plan.window_origin_y_pixels),
        fmt_num(plan.frame_width_pixels),
        fmt_num(plan.frame_height_pixels),
    );
    window_svg.push_str(remainder);
    window_svg
}

fn emit_defs(
    xml: &mut String,
    canvas: &CanvasLayout,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
) {
    xml.push_str("  <defs>\n");

    if let ResolvedBackdrop::LinearGradient(gradient) = &canvas.backdrop {
        let _ = writeln!(
            xml,
            "    <linearGradient id=\"canvas-backdrop\" gradientUnits=\"userSpaceOnUse\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
            fmt_num(gradient.x1_pixels),
            fmt_num(gradient.y1_pixels),
            fmt_num(gradient.x2_pixels),
            fmt_num(gradient.y2_pixels),
        );

        for stop in &gradient.stops {
            let color_hex = stop.color.to_rgb_hex();
            let offset_str = fmt_num(stop.offset);
            if stop.color.is_opaque() {
                let _ = writeln!(
                    xml,
                    "      <stop offset=\"{offset_str}\" stop-color=\"{color_hex}\"/>"
                );
            } else {
                let _ = writeln!(
                    xml,
                    "      <stop offset=\"{offset_str}\" stop-color=\"{color_hex}\" stop-opacity=\"{}\"/>",
                    fmt_num(stop.color.opacity())
                );
            }
        }

        xml.push_str("    </linearGradient>\n");
    }

    if let Some(shadow) = canvas.shadow {
        emit_shadow_filter(xml, canvas, shadow);
    }

    let radius = fmt_num(chrome.metrics.corner_radius_pixels);
    let _ = writeln!(
        xml,
        "    <clipPath id=\"window-clip\">\n      <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{radius}\" ry=\"{radius}\"/>\n    </clipPath>",
        fmt_num(canvas.window_origin_x_pixels),
        fmt_num(canvas.window_origin_y_pixels),
        fmt_num(frame.frame_width_pixels),
        fmt_num(frame.frame_height_pixels),
    );

    xml.push_str("  </defs>\n");
}

fn emit_shadow_filter(xml: &mut String, canvas: &CanvasLayout, shadow: ShadowSpec) {
    let std_deviation = shadow.blur_radius_pixels * 0.5;
    let _ = writeln!(
        xml,
        "    <filter id=\"window-shadow\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" color-interpolation-filters=\"sRGB\">\n      <feDropShadow dx=\"{}\" dy=\"{}\" stdDeviation=\"{}\" flood-color=\"{}\" flood-opacity=\"{}\"/>\n    </filter>",
        fmt_num(canvas.canvas_width_pixels),
        fmt_num(canvas.canvas_height_pixels),
        fmt_num(shadow.offset_x_pixels),
        fmt_num(shadow.offset_y_pixels),
        fmt_num(std_deviation),
        shadow.color.to_hex(),
        fmt_num(shadow.opacity.clamp(0.0, 1.0)),
    );
}

fn emit_canvas_backdrop(xml: &mut String, canvas: &CanvasLayout) {
    let width = fmt_num(canvas.canvas_width_pixels);
    let height = fmt_num(canvas.canvas_height_pixels);

    match &canvas.backdrop {
        ResolvedBackdrop::Transparent => {}
        ResolvedBackdrop::Solid(color) => {
            emit_solid_backdrop_rect(xml, &width, &height, *color);
        }
        ResolvedBackdrop::LinearGradient(_) => {
            let _ = writeln!(
                xml,
                "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"url(#canvas-backdrop)\"/>"
            );
        }
    }
}

fn emit_solid_backdrop_rect(xml: &mut String, width: &str, height: &str, color: RgbaColor) {
    let hex = color.to_rgb_hex();
    if color.is_opaque() {
        let _ = writeln!(
            xml,
            "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"{hex}\"/>"
        );
    } else {
        let _ = writeln!(
            xml,
            "  <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"{hex}\" fill-opacity=\"{}\"/>",
            fmt_num(color.opacity())
        );
    }
}

fn emit_window_shadow(
    xml: &mut String,
    canvas: &CanvasLayout,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
) {
    if canvas.shadow.is_none() {
        return;
    }

    let radius = fmt_num(chrome.metrics.corner_radius_pixels);
    let shadow_fill = match chrome.titlebar {
        TitlebarLayout::TeletypeBezel(_) => chrome.colors.titlebar_background,
        TitlebarLayout::Standard { .. } | TitlebarLayout::WindowsTabStrip(_) => {
            chrome.colors.terminal_background
        }
    };
    let _ = writeln!(
        xml,
        "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{radius}\" ry=\"{radius}\" fill=\"{}\" filter=\"url(#window-shadow)\"/>",
        fmt_num(canvas.window_origin_x_pixels),
        fmt_num(canvas.window_origin_y_pixels),
        fmt_num(frame.frame_width_pixels),
        fmt_num(frame.frame_height_pixels),
        shadow_fill.to_hex(),
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "SVG window emission needs document, theme, chrome, frame, canvas, metrics, and font stack"
)]
fn emit_clipped_window(
    xml: &mut String,
    document: &TerminalDocument,
    theme: &ColorTheme,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
    canvas: &CanvasLayout,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
) {
    xml.push_str("  <g clip-path=\"url(#window-clip)\">\n");

    let win_x = canvas.window_origin_x_pixels;
    let win_y = canvas.window_origin_y_pixels;
    let win_w = frame.frame_width_pixels;
    let win_h = frame.frame_height_pixels;
    let titlebar_h = chrome.metrics.titlebar_height_pixels;
    let viewport_x = win_x + frame.viewport_origin_x_pixels;
    let viewport_y = win_y + frame.viewport_origin_y_pixels;
    let font_family_attr = escape_xml_attr(&font_stack.to_css_font_family());

    if let TitlebarLayout::TeletypeBezel(spec) = &chrome.titlebar {
        emit_teletype_window(
            xml,
            document,
            theme,
            chrome,
            spec,
            win_x,
            win_y,
            win_w,
            win_h,
            titlebar_h,
            viewport_x,
            viewport_y,
            metrics,
            font_stack,
            &font_family_attr,
        );
        xml.push_str("  </g>\n");
        return;
    }

    if titlebar_h > 0.0 {
        emit_standard_or_tabbed_titlebar(
            xml, document, chrome, frame, metrics, font_stack, win_x, win_y, win_w, titlebar_h,
        );
    }

    let body_height = (win_h - titlebar_h).max(0.0);
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        fmt_num(win_x),
        fmt_num(win_y + titlebar_h),
        fmt_num(win_w),
        fmt_num(body_height),
        chrome.colors.terminal_background.to_hex(),
    );

    emit_terminal_rows(
        xml,
        document,
        theme,
        viewport_x,
        viewport_y,
        metrics,
        &font_family_attr,
    );

    xml.push_str("  </g>\n");
}

#[expect(
    clippy::too_many_arguments,
    reason = "titlebar emission needs document title, chrome, frame, metrics, font stack, and bounds"
)]
fn emit_standard_or_tabbed_titlebar(
    xml: &mut String,
    document: &TerminalDocument,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    titlebar_h: f64,
) {
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        fmt_num(win_x),
        fmt_num(win_y),
        fmt_num(win_w),
        fmt_num(titlebar_h),
        chrome.colors.titlebar_background.to_hex(),
    );

    match &chrome.titlebar {
        TitlebarLayout::Standard {
            title_font_weight,
            title_horizontal_clearance_pixels,
        } => {
            emit_full_width_titlebar_divider(
                xml,
                win_x,
                win_y + titlebar_h,
                win_w,
                chrome.colors.titlebar_divider,
            );
            emit_window_controls(xml, win_x, win_y, win_w, chrome);

            if let Some(title) = document.title.as_deref() {
                emit_standard_window_title(
                    xml,
                    title,
                    win_x,
                    win_y,
                    chrome,
                    frame,
                    metrics,
                    font_stack,
                    *title_font_weight,
                    *title_horizontal_clearance_pixels,
                );
            }
        }
        TitlebarLayout::WindowsTabStrip(spec) => {
            if let Some(title) = document.title.as_deref().filter(|text| !text.is_empty()) {
                emit_windows_active_tab(
                    xml, title, win_x, win_y, win_w, titlebar_h, chrome, spec, metrics, font_stack,
                );
            } else {
                emit_full_width_titlebar_divider(
                    xml,
                    win_x,
                    win_y + titlebar_h,
                    win_w,
                    chrome.colors.titlebar_divider,
                );
            }

            emit_window_controls(xml, win_x, win_y, win_w, chrome);
        }
        TitlebarLayout::TeletypeBezel(_) => unreachable!("handled before standard titlebar"),
    }
}

fn emit_full_width_titlebar_divider(
    xml: &mut String,
    win_x: f64,
    divider_y_pixels: f64,
    win_w: f64,
    color: RgbColor,
) {
    let divider_y = fmt_num(divider_y_pixels);
    let _ = writeln!(
        xml,
        "    <line x1=\"{}\" y1=\"{divider_y}\" x2=\"{}\" y2=\"{divider_y}\" stroke=\"{}\" stroke-width=\"1\"/>",
        fmt_num(win_x),
        fmt_num(win_x + win_w),
        color.to_hex(),
    );
}

fn emit_window_controls(
    xml: &mut String,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    chrome: &WindowChrome,
) {
    for control in &chrome.controls {
        match control {
            WindowControlShape::Circle {
                center_x_pixels,
                center_y_pixels,
                radius_pixels,
                fill,
                stroke,
                stroke_width_pixels,
            } => {
                let stroke_attr = stroke.map_or_else(String::new, |stroke_color| {
                    format!(
                        " stroke=\"{}\" stroke-width=\"{}\"",
                        stroke_color.to_hex(),
                        fmt_num(*stroke_width_pixels)
                    )
                });
                let _ = writeln!(
                    xml,
                    "    <circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"{stroke_attr}/>",
                    fmt_num(win_x + center_x_pixels),
                    fmt_num(win_y + center_y_pixels),
                    fmt_num(*radius_pixels),
                    fill.to_hex(),
                );
            }
            WindowControlShape::CircularIconButton {
                anchor,
                center_x_offset_pixels,
                center_y_pixels,
                radius_pixels,
                background,
                glyph,
                glyph_color,
            } => {
                let center_x = resolve_control_x(win_x, win_w, *anchor, *center_x_offset_pixels);
                let center_y = win_y + center_y_pixels;
                let _ = writeln!(
                    xml,
                    "    <circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\"/>",
                    fmt_num(center_x),
                    fmt_num(center_y),
                    fmt_num(*radius_pixels),
                    background.to_hex(),
                );
                emit_circular_glyph(xml, center_x, center_y, *glyph, *glyph_color);
            }
            WindowControlShape::FlatIconButton {
                anchor,
                center_x_offset_pixels,
                center_y_pixels,
                glyph,
                glyph_color,
            } => {
                let center_x = resolve_control_x(win_x, win_w, *anchor, *center_x_offset_pixels);
                let center_y = win_y + center_y_pixels;
                emit_flat_glyph(xml, center_x, center_y, *glyph, *glyph_color);
            }
        }
    }
}

fn resolve_control_x(
    win_x: f64,
    win_w: f64,
    anchor: ControlHorizontalAnchor,
    offset_pixels: f64,
) -> f64 {
    match anchor {
        ControlHorizontalAnchor::LeftEdge => win_x + offset_pixels,
        ControlHorizontalAnchor::RightEdge => win_x + win_w - offset_pixels,
    }
}

fn emit_circular_glyph(
    xml: &mut String,
    center_x: f64,
    center_y: f64,
    glyph: WindowControlGlyph,
    color: RgbColor,
) {
    let hex = color.to_hex();
    match glyph {
        WindowControlGlyph::Minimize => {
            let line_y = fmt_num(center_y + 2.5);
            let _ = writeln!(
                xml,
                "    <line x1=\"{}\" y1=\"{line_y}\" x2=\"{}\" y2=\"{line_y}\" stroke=\"{hex}\" stroke-width=\"1.5\" stroke-linecap=\"round\"/>",
                fmt_num(center_x - 4.0),
                fmt_num(center_x + 4.0),
            );
        }
        WindowControlGlyph::Maximize => {
            let _ = writeln!(
                xml,
                "    <rect x=\"{}\" y=\"{}\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"none\" stroke=\"{hex}\" stroke-width=\"1.4\"/>",
                fmt_num(center_x - 3.8),
                fmt_num(center_y - 3.8),
            );
        }
        WindowControlGlyph::Close => {
            let left = fmt_num(center_x - 3.6);
            let right = fmt_num(center_x + 3.6);
            let top = fmt_num(center_y - 3.6);
            let bottom = fmt_num(center_y + 3.6);
            let _ = writeln!(
                xml,
                "    <path d=\"M{left} {top} L{right} {bottom} M{right} {top} L{left} {bottom}\" stroke=\"{hex}\" stroke-width=\"1.5\" stroke-linecap=\"round\"/>",
            );
        }
    }
}

fn emit_flat_glyph(
    xml: &mut String,
    center_x: f64,
    center_y: f64,
    glyph: WindowControlGlyph,
    color: RgbColor,
) {
    let hex = color.to_hex();
    match glyph {
        WindowControlGlyph::Minimize => {
            let line_y = fmt_num(center_y);
            let _ = writeln!(
                xml,
                "    <line x1=\"{}\" y1=\"{line_y}\" x2=\"{}\" y2=\"{line_y}\" stroke=\"{hex}\" stroke-width=\"1\"/>",
                fmt_num(center_x - 5.0),
                fmt_num(center_x + 5.0),
            );
        }
        WindowControlGlyph::Maximize => {
            let _ = writeln!(
                xml,
                "    <rect x=\"{}\" y=\"{}\" width=\"9\" height=\"9\" rx=\"0.5\" fill=\"none\" stroke=\"{hex}\" stroke-width=\"1\"/>",
                fmt_num(center_x - 4.5),
                fmt_num(center_y - 4.5),
            );
        }
        WindowControlGlyph::Close => {
            let left = fmt_num(center_x - 4.75);
            let right = fmt_num(center_x + 4.75);
            let top = fmt_num(center_y - 4.75);
            let bottom = fmt_num(center_y + 4.75);
            let _ = writeln!(
                xml,
                "    <path d=\"M{left} {top} L{right} {bottom} M{right} {top} L{left} {bottom}\" stroke=\"{hex}\" stroke-width=\"1\"/>",
            );
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "title layout needs string, origin, chrome, frame, metrics, font stack, weight, and clearance"
)]
fn emit_standard_window_title(
    xml: &mut String,
    title: &str,
    win_x: f64,
    win_y: f64,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
    font_weight: u16,
    horizontal_clearance_pixels: f64,
) {
    if title.is_empty() {
        return;
    }

    let title_font_size = (metrics.font_size_pixels * TITLE_SIZE_SCALE)
        .clamp(TITLE_MIN_SIZE_PIXELS, TITLE_MAX_SIZE_PIXELS);
    let char_width = title_font_size * TITLE_CHAR_WIDTH_RATIO;
    let available_width = 2.0_f64
        .mul_add(-horizontal_clearance_pixels, frame.frame_width_pixels)
        .max(0.0);
    let max_columns = usize_from_f64_floor(available_width / char_width);
    if max_columns == 0 {
        return;
    }

    let display_title = truncate_to_display_columns(title, max_columns);
    if display_title.is_empty() {
        return;
    }

    let use_title_clip = chrome.control_alignment != ControlAlignment::None;
    if use_title_clip {
        emit_inline_title_clip(
            xml,
            win_x + horizontal_clearance_pixels,
            win_y,
            available_width,
            chrome.metrics.titlebar_height_pixels,
        );
    }

    let baseline_y = title_font_size.mul_add(
        0.35,
        chrome.metrics.titlebar_height_pixels.mul_add(0.5, win_y),
    );
    let (anchor_attr, x_pixels) = match chrome.title_alignment {
        TitleAlignment::Centered => ("middle", frame.frame_width_pixels.mul_add(0.5, win_x)),
        TitleAlignment::Left => ("start", win_x + horizontal_clearance_pixels),
    };
    let clip_attr = if use_title_clip {
        " clip-path=\"url(#window-title-clip)\""
    } else {
        ""
    };

    let _ = writeln!(
        xml,
        "    <text x=\"{}\" y=\"{}\"{clip_attr} text-anchor=\"{anchor_attr}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"{font_weight}\" fill=\"{}\">{}</text>",
        fmt_num(x_pixels),
        fmt_num(baseline_y),
        escape_xml_attr(&font_stack.to_css_font_family()),
        fmt_num(title_font_size),
        chrome.colors.title_text.to_hex(),
        escape_xml_text(&display_title),
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "Windows tab strip emission needs title, window geometry, chrome, tab spec, metrics, and font stack"
)]
fn emit_windows_active_tab(
    xml: &mut String,
    title: &str,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    titlebar_h: f64,
    chrome: &WindowChrome,
    spec: &WindowsTabStripSpec,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
) {
    let tab_font_size = (metrics.font_size_pixels * 0.86).clamp(11.0, 13.0);
    let tab_width = compute_windows_tab_width(title, win_w, tab_font_size, spec);
    let tab_x = win_x + spec.tab_left_inset_pixels;
    let tab_y = win_y + spec.tab_top_inset_pixels;
    let tab_h = (titlebar_h - spec.tab_top_inset_pixels).max(0.0);
    let icon_cy = tab_h.mul_add(0.5, tab_y);

    emit_windows_tab_divider(
        xml,
        win_x,
        win_y + titlebar_h,
        win_w,
        tab_x,
        tab_width,
        chrome,
        spec,
    );
    emit_windows_tab_shell(xml, tab_x, tab_y, tab_width, tab_h, spec);
    emit_windows_tab_badge(xml, tab_x + 10.0, icon_cy, spec);
    emit_windows_tab_title_and_close(
        xml,
        title,
        tab_x,
        tab_y,
        tab_width,
        tab_h,
        icon_cy,
        tab_font_size,
        spec,
        font_stack,
    );
    emit_windows_strip_accessory(xml, win_x, win_w, tab_x, tab_width, icon_cy, spec);
}

fn compute_windows_tab_width(
    title: &str,
    win_w: f64,
    tab_font_size: f64,
    spec: &WindowsTabStripSpec,
) -> f64 {
    let title_columns = title.width();
    let desired_width =
        usize_to_f64(title_columns).mul_add(tab_font_size * TITLE_CHAR_WIDTH_RATIO, 64.0);
    let available_room = win_w - spec.right_strip_reserve_pixels;

    if available_room >= spec.tab_min_width_pixels {
        desired_width.clamp(
            spec.tab_min_width_pixels,
            spec.tab_max_width_pixels.min(available_room),
        )
    } else {
        desired_width.clamp(100.0, (win_w - 196.0).clamp(100.0, 140.0))
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "divider segments align around the active tab bounds"
)]
fn emit_windows_tab_divider(
    xml: &mut String,
    win_x: f64,
    divider_y_pixels: f64,
    win_w: f64,
    tab_x: f64,
    tab_width: f64,
    chrome: &WindowChrome,
    spec: &WindowsTabStripSpec,
) {
    if spec.tab_background != chrome.colors.terminal_background {
        emit_full_width_titlebar_divider(
            xml,
            win_x,
            divider_y_pixels,
            win_w,
            chrome.colors.titlebar_divider,
        );
        return;
    }

    let divider_y = fmt_num(divider_y_pixels);
    let divider_hex = chrome.colors.titlebar_divider.to_hex();
    let _ = writeln!(
        xml,
        "    <line x1=\"{}\" y1=\"{divider_y}\" x2=\"{}\" y2=\"{divider_y}\" stroke=\"{divider_hex}\" stroke-width=\"1\"/>",
        fmt_num(win_x),
        fmt_num(tab_x),
    );
    let _ = writeln!(
        xml,
        "    <line x1=\"{}\" y1=\"{divider_y}\" x2=\"{}\" y2=\"{divider_y}\" stroke=\"{divider_hex}\" stroke-width=\"1\"/>",
        fmt_num(tab_x + tab_width),
        fmt_num(win_x + win_w),
    );
}

fn emit_windows_tab_shell(
    xml: &mut String,
    tab_x: f64,
    tab_y: f64,
    tab_width: f64,
    tab_h: f64,
    spec: &WindowsTabStripSpec,
) {
    let radius = spec
        .tab_corner_radius_pixels
        .min(tab_width * 0.5)
        .min(tab_h);
    let left = fmt_num(tab_x);
    let right = fmt_num(tab_x + tab_width);
    let top = fmt_num(tab_y);
    let bottom = fmt_num(tab_y + tab_h);
    let inner_left = fmt_num(tab_x + radius);
    let inner_right = fmt_num(tab_x + tab_width - radius);
    let arc_y = fmt_num(tab_y + radius);
    let outline_d = format!(
        "M {left} {bottom} L {left} {arc_y} Q {left} {top} {inner_left} {top} L {inner_right} {top} Q {right} {top} {right} {arc_y} L {right} {bottom}"
    );

    let _ = writeln!(
        xml,
        "    <path d=\"{outline_d} Z\" fill=\"{}\"/>",
        spec.tab_background.to_hex(),
    );
    let _ = writeln!(
        xml,
        "    <path d=\"{outline_d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1\"/>",
        spec.tab_border.to_hex(),
    );
}

fn emit_windows_tab_badge(xml: &mut String, icon_x: f64, icon_cy: f64, spec: &WindowsTabStripSpec) {
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"15\" height=\"12\" rx=\"2\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.75\"/>",
        fmt_num(icon_x),
        fmt_num(icon_cy - 6.0),
        spec.badge_background.to_hex(),
        spec.badge_border.to_hex(),
    );
    let _ = writeln!(
        xml,
        "    <path d=\"M{} {} L{} {} L{} {} M{} {} L{} {}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.25\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
        fmt_num(icon_x + 3.2),
        fmt_num(icon_cy - 2.6),
        fmt_num(icon_x + 6.4),
        fmt_num(icon_cy),
        fmt_num(icon_x + 3.2),
        fmt_num(icon_cy + 2.6),
        fmt_num(icon_x + 7.6),
        fmt_num(icon_cy + 2.6),
        fmt_num(icon_x + 11.4),
        fmt_num(icon_cy + 2.6),
        spec.badge_glyph.to_hex(),
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "tab title and close button share computed tab dimensions"
)]
fn emit_windows_tab_title_and_close(
    xml: &mut String,
    title: &str,
    tab_x: f64,
    tab_y: f64,
    tab_width: f64,
    tab_h: f64,
    icon_cy: f64,
    tab_font_size: f64,
    spec: &WindowsTabStripSpec,
    font_stack: &SvgFontStack,
) {
    let text_x = tab_x + 32.0;
    let text_avail = (tab_width - 58.0).max(0.0);
    let char_width = tab_font_size * TITLE_CHAR_WIDTH_RATIO;
    let max_columns = usize_from_f64_floor(text_avail / char_width);
    if max_columns > 0 {
        let display_title = truncate_to_display_columns(title, max_columns);
        if !display_title.is_empty() {
            emit_inline_title_clip(xml, text_x, tab_y, text_avail, tab_h);
            let baseline_y = tab_font_size.mul_add(0.35, icon_cy);
            let _ = writeln!(
                xml,
                "    <text x=\"{}\" y=\"{}\" clip-path=\"url(#window-title-clip)\" text-anchor=\"start\" font-family=\"{}\" font-size=\"{}\" font-weight=\"400\" fill=\"{}\">{}</text>",
                fmt_num(text_x),
                fmt_num(baseline_y),
                escape_xml_attr(&font_stack.to_css_font_family()),
                fmt_num(tab_font_size),
                spec.tab_text.to_hex(),
                escape_xml_text(&display_title),
            );
        }
    }

    let tab_close_x = tab_x + tab_width - 14.0;
    let close_left = fmt_num(tab_close_x - 3.75);
    let close_right = fmt_num(tab_close_x + 3.75);
    let close_top = fmt_num(icon_cy - 3.75);
    let close_bottom = fmt_num(icon_cy + 3.75);
    let _ = writeln!(
        xml,
        "    <path d=\"M{close_left} {close_top} L{close_right} {close_bottom} M{close_right} {close_top} L{close_left} {close_bottom}\" stroke=\"{}\" stroke-width=\"1\" stroke-linecap=\"round\" stroke-opacity=\"0.72\"/>",
        spec.tab_text.to_hex(),
    );
}

fn emit_windows_strip_accessory(
    xml: &mut String,
    win_x: f64,
    win_w: f64,
    tab_x: f64,
    tab_width: f64,
    icon_cy: f64,
    spec: &WindowsTabStripSpec,
) {
    let plus_cx = tab_x + tab_width + 17.0;
    let sep_x = plus_cx + 15.0;
    let chev_cx = sep_x + 14.0;
    let caption_left_edge = win_x + win_w - spec.caption_controls_width_pixels;
    if chev_cx + 10.0 >= caption_left_edge - 16.0 {
        return;
    }

    let accessory_hex = spec.strip_accessory_color.to_hex();
    let _ = writeln!(
        xml,
        "    <path d=\"M{} {} L{} {} M{} {} L{} {}\" stroke=\"{accessory_hex}\" stroke-width=\"1.1\" stroke-linecap=\"round\"/>",
        fmt_num(plus_cx - 4.5),
        fmt_num(icon_cy),
        fmt_num(plus_cx + 4.5),
        fmt_num(icon_cy),
        fmt_num(plus_cx),
        fmt_num(icon_cy - 4.5),
        fmt_num(plus_cx),
        fmt_num(icon_cy + 4.5),
    );
    let sep_x_str = fmt_num(sep_x);
    let _ = writeln!(
        xml,
        "    <line x1=\"{sep_x_str}\" y1=\"{}\" x2=\"{sep_x_str}\" y2=\"{}\" stroke=\"{accessory_hex}\" stroke-width=\"1\" stroke-opacity=\"0.35\"/>",
        fmt_num(icon_cy - 7.0),
        fmt_num(icon_cy + 7.0),
    );
    let _ = writeln!(
        xml,
        "    <path d=\"M{} {} L{} {} L{} {}\" fill=\"none\" stroke=\"{accessory_hex}\" stroke-width=\"1.1\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
        fmt_num(chev_cx - 3.5),
        fmt_num(icon_cy - 1.5),
        fmt_num(chev_cx),
        fmt_num(icon_cy + 2.0),
        fmt_num(chev_cx + 3.5),
        fmt_num(icon_cy - 1.5),
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "teletype hardware bezel renders chassis, header details, recessed well, and terminal rows together"
)]
fn emit_teletype_window(
    xml: &mut String,
    document: &TerminalDocument,
    theme: &ColorTheme,
    chrome: &WindowChrome,
    spec: &TeletypeBezelSpec,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    win_h: f64,
    titlebar_h: f64,
    viewport_x: f64,
    viewport_y: f64,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
    font_family_attr: &str,
) {
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        fmt_num(win_x),
        fmt_num(win_y),
        fmt_num(win_w),
        fmt_num(win_h),
        chrome.colors.titlebar_background.to_hex(),
    );

    emit_teletype_louvers_and_led(xml, win_x, win_y, spec);
    emit_teletype_nameplate(
        xml,
        document.title.as_deref(),
        win_x,
        win_y,
        win_w,
        chrome,
        spec,
        metrics,
        font_stack,
    );
    emit_teletype_brand_and_keycap(xml, win_x, win_y, win_w, spec, font_family_attr);

    let well_x = win_x + spec.bezel_thickness_pixels;
    let well_y = win_y + titlebar_h;
    let well_w = 2.0_f64
        .mul_add(-spec.bezel_thickness_pixels, win_w)
        .max(0.0);
    let well_h = (win_h - titlebar_h - spec.bezel_thickness_pixels).max(0.0);
    let well_r = fmt_num(spec.well_corner_radius_pixels);

    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{well_r}\" ry=\"{well_r}\" fill=\"{}\"/>",
        fmt_num(well_x),
        fmt_num(well_y),
        fmt_num(well_w),
        fmt_num(well_h),
        chrome.colors.terminal_background.to_hex(),
    );

    let _ = writeln!(
        xml,
        "    <defs><clipPath id=\"teletype-well-clip\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{well_r}\" ry=\"{well_r}\"/></clipPath></defs>",
        fmt_num(well_x),
        fmt_num(well_y),
        fmt_num(well_w),
        fmt_num(well_h),
    );

    xml.push_str("    <g clip-path=\"url(#teletype-well-clip)\">\n");
    emit_terminal_rows(
        xml,
        document,
        theme,
        viewport_x,
        viewport_y,
        metrics,
        font_family_attr,
    );
    let shadow_y = fmt_num(well_y + 1.0);
    let _ = writeln!(
        xml,
        "      <path d=\"M{} {shadow_y} H{}\" stroke=\"#000000\" stroke-opacity=\"{}\" stroke-width=\"1.5\"/>",
        fmt_num(well_x + 5.0),
        fmt_num(well_x + well_w - 5.0),
        fmt_num(spec.well_top_shadow_opacity),
    );
    xml.push_str("    </g>\n");

    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{well_r}\" ry=\"{well_r}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1\"/>",
        fmt_num(well_x),
        fmt_num(well_y),
        fmt_num(well_w),
        fmt_num(well_h),
        spec.well_border_color.to_hex(),
    );
}

fn emit_teletype_louvers_and_led(
    xml: &mut String,
    win_x: f64,
    win_y: f64,
    spec: &TeletypeBezelSpec,
) {
    let groove_hex = spec.groove_color.to_hex();
    let louver_x = win_x + 18.0;
    let louver_y = fmt_num(win_y + 15.0);

    for idx in 0..4 {
        let slot_x = f64::from(idx).mul_add(5.5, louver_x);
        let _ = writeln!(
            xml,
            "    <rect x=\"{}\" y=\"{louver_y}\" width=\"2.5\" height=\"12\" rx=\"1.25\" fill=\"{groove_hex}\"/>",
            fmt_num(slot_x),
        );
    }

    let led_center_x = fmt_num(louver_x + 31.0);
    let led_center_y = fmt_num(win_y + 21.0);
    let _ = writeln!(
        xml,
        "    <circle cx=\"{led_center_x}\" cy=\"{led_center_y}\" r=\"5.2\" fill=\"{groove_hex}\"/>"
    );
    let _ = writeln!(
        xml,
        "    <circle cx=\"{led_center_x}\" cy=\"{led_center_y}\" r=\"3.6\" fill=\"{}\"/>",
        spec.led_color.to_hex(),
    );
    let _ = writeln!(
        xml,
        "    <circle cx=\"{}\" cy=\"{}\" r=\"1\" fill=\"#ffffff\" fill-opacity=\"0.82\"/>",
        fmt_num(louver_x + 29.9),
        fmt_num(win_y + 19.9),
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "teletype nameplate layout derives pill width and title clipping from header geometry"
)]
fn emit_teletype_nameplate(
    xml: &mut String,
    title: Option<&str>,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    chrome: &WindowChrome,
    spec: &TeletypeBezelSpec,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
) {
    let Some(title) = title.filter(|text| !text.is_empty()) else {
        let groove_hex = spec.groove_color.to_hex();
        let center_x = win_w.mul_add(0.5, win_x);
        let top_y = fmt_num(win_y + 19.0);
        let bottom_y = fmt_num(win_y + 23.0);
        let _ = writeln!(
            xml,
            "    <line x1=\"{}\" y1=\"{top_y}\" x2=\"{}\" y2=\"{top_y}\" stroke=\"{groove_hex}\" stroke-width=\"1.4\" stroke-linecap=\"round\"/>",
            fmt_num(center_x - 44.0),
            fmt_num(center_x + 44.0),
        );
        let _ = writeln!(
            xml,
            "    <line x1=\"{}\" y1=\"{bottom_y}\" x2=\"{}\" y2=\"{bottom_y}\" stroke=\"{groove_hex}\" stroke-width=\"1.4\" stroke-linecap=\"round\"/>",
            fmt_num(center_x - 28.0),
            fmt_num(center_x + 28.0),
        );
        return;
    };

    let max_plate_w = 2.0_f64
        .mul_add(-spec.header_side_clearance_pixels, win_w)
        .max(0.0)
        .min(spec.nameplate_max_width_pixels);
    if max_plate_w < 48.0 {
        return;
    }

    let title_font_size = (metrics.font_size_pixels * 0.86).clamp(11.0, 12.5);
    let char_width = title_font_size * TITLE_CHAR_WIDTH_RATIO;
    let desired_w = usize_to_f64(title.width()).mul_add(char_width, 28.0);
    let min_plate_w = spec.nameplate_min_width_pixels.min(max_plate_w);
    let plate_w = desired_w.clamp(min_plate_w, max_plate_w);
    let plate_x = (win_w - plate_w).mul_add(0.5, win_x);
    let plate_y = win_y + 9.0;

    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"24\" rx=\"4\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.9\"/>",
        fmt_num(plate_x),
        fmt_num(plate_y),
        fmt_num(plate_w),
        spec.nameplate_fill.to_hex(),
        spec.nameplate_border.to_hex(),
    );

    let text_avail = (plate_w - 20.0).max(0.0);
    let max_columns = usize_from_f64_floor(text_avail / char_width);
    if max_columns == 0 {
        return;
    }

    let display_title = truncate_to_display_columns(title, max_columns);
    if display_title.is_empty() {
        return;
    }

    emit_inline_title_clip(xml, plate_x + 8.0, plate_y, (plate_w - 16.0).max(0.0), 24.0);
    let baseline_y = title_font_size.mul_add(0.35, plate_y + 12.0);
    let _ = writeln!(
        xml,
        "    <text x=\"{}\" y=\"{}\" clip-path=\"url(#window-title-clip)\" text-anchor=\"middle\" font-family=\"{}\" font-size=\"{}\" font-weight=\"600\" fill=\"{}\">{}</text>",
        fmt_num(plate_w.mul_add(0.5, plate_x)),
        fmt_num(baseline_y),
        escape_xml_attr(&font_stack.to_css_font_family()),
        fmt_num(title_font_size),
        chrome.colors.title_text.to_hex(),
        escape_xml_text(&display_title),
    );
}

fn emit_teletype_brand_and_keycap(
    xml: &mut String,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    spec: &TeletypeBezelSpec,
    font_family_attr: &str,
) {
    let key_x = win_x + win_w - 32.0;
    let key_y = win_y + 14.0;

    let _ = writeln!(
        xml,
        "    <text x=\"{}\" y=\"{}\" text-anchor=\"end\" font-family=\"{font_family_attr}\" font-size=\"9.5\" font-weight=\"700\" letter-spacing=\"0.9\" fill=\"{}\" fill-opacity=\"0.88\">SNAPTTY</text>",
        fmt_num(key_x - 8.0),
        fmt_num(win_y + 24.5),
        spec.brand_text_color.to_hex(),
    );
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"14\" height=\"14\" rx=\"3\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
        fmt_num(key_x),
        fmt_num(key_y),
        spec.keycap_base_fill.to_hex(),
        spec.nameplate_border.to_hex(),
    );
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"8.8\" height=\"7\" rx=\"1.5\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.85\" stroke-opacity=\"0.82\"/>",
        fmt_num(key_x + 2.6),
        fmt_num(key_y + 2.2),
        spec.keycap_top_fill.to_hex(),
        spec.keycap_top_stroke.to_hex(),
    );
}

fn emit_inline_title_clip(xml: &mut String, x: f64, y: f64, width: f64, height: f64) {
    let _ = writeln!(
        xml,
        "    <defs><clipPath id=\"window-title-clip\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath></defs>",
        fmt_num(x),
        fmt_num(y),
        fmt_num(width),
        fmt_num(height),
    );
}

fn emit_terminal_rows(
    xml: &mut String,
    document: &TerminalDocument,
    theme: &ColorTheme,
    viewport_x: f64,
    viewport_y: f64,
    metrics: CellMetrics,
    font_family_attr: &str,
) {
    let mut resolved_rows: Vec<(f64, Vec<(&PositionedCell, ResolvedCellColors)>)> = Vec::new();
    let mut batch = BoxDrawingBatch::new();
    let mut row_index: usize = 0;

    for row in document
        .prompt_rows
        .iter()
        .chain(document.output_rows.iter())
    {
        if !row.is_empty() {
            let row_top_y = usize_to_f64(row_index).mul_add(metrics.cell_height_pixels, viewport_y);
            let resolved_cells: Vec<(&PositionedCell, ResolvedCellColors)> = row
                .cells
                .iter()
                .map(|cell| (cell, resolve_cell_colors(&cell.style, theme)))
                .collect();

            emit_row_backgrounds(xml, &resolved_cells, viewport_x, row_top_y, metrics);
            collect_row_box_primitives(&mut batch, &resolved_cells, viewport_x, row_top_y, metrics);
            resolved_rows.push((row_top_y, resolved_cells));
        }

        row_index += 1;
    }

    batch.emit_svg(xml, metrics);

    for (row_top_y, resolved_cells) in resolved_rows {
        emit_row_text_runs(
            xml,
            &resolved_cells,
            viewport_x,
            row_top_y,
            metrics,
            font_family_attr,
        );
        emit_row_decorations(xml, &resolved_cells, viewport_x, row_top_y, metrics);
    }

    if let Some(footer_text) = document.truncation_footer_text() {
        let row_top_y = usize_to_f64(row_index).mul_add(metrics.cell_height_pixels, viewport_y);
        emit_truncation_footer_row(
            xml,
            &footer_text,
            theme,
            viewport_x,
            row_top_y,
            metrics,
            font_family_attr,
        );
    }
}

fn collect_row_box_primitives(
    batch: &mut BoxDrawingBatch,
    cells: &[(&PositionedCell, ResolvedCellColors)],
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
) {
    for (cell, colors) in cells {
        if let CellGlyphKind::VectorPrimitive(ch) = classify_cell_glyph(cell, *colors) {
            let cell_x = f64::from(cell.column).mul_add(metrics.cell_width_pixels, viewport_x);
            let cell_width = f64::from(cell.width_columns.max(1)) * metrics.cell_width_pixels;
            batch.push_cell(
                ch,
                cell_x,
                row_top_y,
                cell_width,
                metrics.cell_height_pixels,
                metrics,
                *colors,
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BackgroundSpan {
    start_column: u16,
    end_column: u16,
    color: RgbColor,
}

fn emit_row_backgrounds(
    xml: &mut String,
    cells: &[(&PositionedCell, ResolvedCellColors)],
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
) {
    let mut active_span: Option<BackgroundSpan> = None;

    for (cell, colors) in cells {
        let Some(bg_color) = colors.background else {
            flush_background_span(xml, active_span.take(), viewport_x, row_top_y, metrics);
            continue;
        };

        let cell_end = cell.end_column();
        match &mut active_span {
            Some(span) if span.end_column == cell.column && span.color == bg_color => {
                span.end_column = cell_end;
            }
            _ => {
                flush_background_span(xml, active_span.take(), viewport_x, row_top_y, metrics);
                active_span = Some(BackgroundSpan {
                    start_column: cell.column,
                    end_column: cell_end,
                    color: bg_color,
                });
            }
        }
    }

    flush_background_span(xml, active_span, viewport_x, row_top_y, metrics);
}

fn flush_background_span(
    xml: &mut String,
    span: Option<BackgroundSpan>,
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
) {
    let Some(span) = span else {
        return;
    };

    let span_columns = span.end_column.saturating_sub(span.start_column);
    if span_columns == 0 {
        return;
    }

    let x = f64::from(span.start_column).mul_add(metrics.cell_width_pixels, viewport_x);
    let width = f64::from(span_columns) * metrics.cell_width_pixels;
    let _ = writeln!(
        xml,
        "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" shape-rendering=\"crispEdges\"/>",
        fmt_num(x),
        fmt_num(row_top_y),
        fmt_num(width),
        fmt_num(metrics.cell_height_pixels),
        span.color.to_hex(),
    );
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TextRunStyle {
    foreground: RgbColor,
    foreground_opacity_bits: u64,
    bold: bool,
    italic: bool,
}

impl TextRunStyle {
    const fn from_cell(cell: &PositionedCell, colors: ResolvedCellColors) -> Self {
        Self {
            foreground: colors.foreground,
            foreground_opacity_bits: colors.foreground_opacity.to_bits(),
            bold: cell.style.attributes.bold,
            italic: cell.style.attributes.italic,
        }
    }

    const fn foreground_opacity(self) -> f64 {
        f64::from_bits(self.foreground_opacity_bits)
    }
}

enum CellGlyphKind {
    Skip,
    VectorPrimitive(char),
    Text,
}

fn classify_cell_glyph(cell: &PositionedCell, colors: ResolvedCellColors) -> CellGlyphKind {
    if !colors.draw_text || cell.text == " " {
        CellGlyphKind::Skip
    } else if let Some(ch) = box_or_block_char(&cell.text) {
        CellGlyphKind::VectorPrimitive(ch)
    } else {
        CellGlyphKind::Text
    }
}

struct ActiveTextRun {
    start_column: u16,
    end_column: u16,
    style: TextRunStyle,
    text: String,
    coalesceable_monospace: bool,
}

fn emit_row_text_runs(
    xml: &mut String,
    cells: &[(&PositionedCell, ResolvedCellColors)],
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
    font_family_attr: &str,
) {
    let mut runs: Vec<ActiveTextRun> = Vec::new();

    for (cell, colors) in cells {
        match classify_cell_glyph(cell, *colors) {
            CellGlyphKind::Skip | CellGlyphKind::VectorPrimitive(_) => continue,
            CellGlyphKind::Text => {}
        }

        let style = TextRunStyle::from_cell(cell, *colors);
        let is_coalesceable =
            cell.width_columns == 1 && is_coalesceable_monospace_glyph(&cell.text);
        let cell_end = cell.end_column();

        let can_extend = is_coalesceable
            && runs.last().is_some_and(|prev| {
                prev.coalesceable_monospace && prev.end_column == cell.column && prev.style == style
            });

        if can_extend {
            if let Some(prev) = runs.last_mut() {
                prev.text.push_str(&cell.text);
                prev.end_column = cell_end;
            }
        } else {
            runs.push(ActiveTextRun {
                start_column: cell.column,
                end_column: cell_end,
                style,
                text: cell.text.clone(),
                coalesceable_monospace: is_coalesceable,
            });
        }
    }

    if runs.is_empty() {
        return;
    }

    let baseline_y = row_top_y + metrics.baseline_offset_pixels;
    let _ = write!(
        xml,
        "    <text x=\"{}\" y=\"{}\" font-family=\"{font_family_attr}\" font-size=\"{}\" xml:space=\"preserve\">",
        fmt_num(viewport_x),
        fmt_num(baseline_y),
        fmt_num(metrics.font_size_pixels),
    );

    for run in runs {
        let run_x = f64::from(run.start_column).mul_add(metrics.cell_width_pixels, viewport_x);
        let mut attrs = format!(
            "x=\"{}\" fill=\"{}\"",
            fmt_num(run_x),
            run.style.foreground.to_hex()
        );

        let opacity = run.style.foreground_opacity();
        if opacity < 1.0 {
            let _ = write!(attrs, " fill-opacity=\"{}\"", fmt_num(opacity));
        }

        if run.style.bold {
            attrs.push_str(" font-weight=\"bold\"");
        }

        if run.style.italic {
            attrs.push_str(" font-style=\"italic\"");
        }

        let _ = write!(xml, "<tspan {attrs}>{}</tspan>", escape_xml_text(&run.text));
    }

    xml.push_str("</text>\n");
}

fn is_coalesceable_monospace_glyph(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(ch) = chars.next() else {
        return false;
    };

    chars.next().is_none() && ch.is_ascii_graphic()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DecorationSpan {
    start_column: u16,
    end_column: u16,
    color: RgbColor,
    opacity_bits: u64,
}

fn emit_row_decorations(
    xml: &mut String,
    cells: &[(&PositionedCell, ResolvedCellColors)],
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
) {
    emit_decoration_pass(
        xml,
        cells,
        |cell| cell.style.attributes.underline,
        viewport_x,
        row_top_y + metrics.underline_offset_pixels,
        metrics,
    );
    emit_decoration_pass(
        xml,
        cells,
        |cell| cell.style.attributes.strikethrough,
        viewport_x,
        row_top_y + metrics.strikethrough_offset_pixels,
        metrics,
    );
}

fn emit_decoration_pass(
    xml: &mut String,
    cells: &[(&PositionedCell, ResolvedCellColors)],
    predicate: impl Fn(&PositionedCell) -> bool,
    viewport_x: f64,
    line_y_pixels: f64,
    metrics: CellMetrics,
) {
    let mut active: Option<DecorationSpan> = None;

    for (cell, colors) in cells {
        if !predicate(cell) {
            flush_decoration_span(xml, active.take(), viewport_x, line_y_pixels, metrics);
            continue;
        }

        let opacity_bits = colors.foreground_opacity.to_bits();
        let cell_end = cell.end_column();
        match &mut active {
            Some(span)
                if span.end_column == cell.column
                    && span.color == colors.foreground
                    && span.opacity_bits == opacity_bits =>
            {
                span.end_column = cell_end;
            }
            _ => {
                flush_decoration_span(xml, active.take(), viewport_x, line_y_pixels, metrics);
                active = Some(DecorationSpan {
                    start_column: cell.column,
                    end_column: cell_end,
                    color: colors.foreground,
                    opacity_bits,
                });
            }
        }
    }

    flush_decoration_span(xml, active, viewport_x, line_y_pixels, metrics);
}

fn flush_decoration_span(
    xml: &mut String,
    span: Option<DecorationSpan>,
    viewport_x: f64,
    line_y_pixels: f64,
    metrics: CellMetrics,
) {
    let Some(span) = span else {
        return;
    };

    if span.end_column <= span.start_column {
        return;
    }

    let x1 = f64::from(span.start_column).mul_add(metrics.cell_width_pixels, viewport_x);
    let x2 = f64::from(span.end_column).mul_add(metrics.cell_width_pixels, viewport_x);
    let y = fmt_num(line_y_pixels);
    let opacity = f64::from_bits(span.opacity_bits);
    let opacity_attr = if opacity < 1.0 {
        format!(" stroke-opacity=\"{}\"", fmt_num(opacity))
    } else {
        String::new()
    };

    let _ = writeln!(
        xml,
        "    <line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{}\" stroke-width=\"{}\"{opacity_attr}/>",
        fmt_num(x1),
        fmt_num(x2),
        span.color.to_hex(),
        fmt_num(metrics.decoration_thickness_pixels),
    );
}

fn emit_truncation_footer_row(
    xml: &mut String,
    footer_text: &str,
    theme: &ColorTheme,
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
    font_family_attr: &str,
) {
    let muted_color = theme
        .foreground
        .blend(theme.background, TRUNCATION_FOOTER_BLEND);
    let baseline_y = row_top_y + metrics.baseline_offset_pixels;

    let _ = writeln!(
        xml,
        "    <text x=\"{}\" y=\"{}\" font-family=\"{font_family_attr}\" font-size=\"{}\" font-style=\"italic\" fill=\"{}\">{}</text>",
        fmt_num(viewport_x),
        fmt_num(baseline_y),
        fmt_num(metrics.font_size_pixels),
        muted_color.to_hex(),
        escape_xml_text(footer_text),
    );
}

fn emit_window_border(
    xml: &mut String,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
    canvas: &CanvasLayout,
) {
    if let Some(highlight) = chrome.colors.inner_highlight {
        let inset = 1.5;
        let inner_width = 2.0_f64.mul_add(-inset, frame.frame_width_pixels).max(0.0);
        let inner_height = 2.0_f64.mul_add(-inset, frame.frame_height_pixels).max(0.0);
        let inner_radius = (chrome.metrics.corner_radius_pixels - inset).max(0.0);
        let _ = writeln!(
            xml,
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.75\" stroke-opacity=\"0.65\"/>",
            fmt_num(canvas.window_origin_x_pixels + inset),
            fmt_num(canvas.window_origin_y_pixels + inset),
            fmt_num(inner_width),
            fmt_num(inner_height),
            fmt_num(inner_radius),
            fmt_num(inner_radius),
            highlight.to_hex(),
        );
    }

    let border_width = chrome.metrics.border_width_pixels;
    if border_width <= 0.0 {
        return;
    }

    let half_stroke = border_width * 0.5;
    let width = (frame.frame_width_pixels - border_width).max(0.0);
    let height = (frame.frame_height_pixels - border_width).max(0.0);
    let radius = (chrome.metrics.corner_radius_pixels - half_stroke).max(0.0);

    let _ = writeln!(
        xml,
        "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{}\"/>",
        fmt_num(canvas.window_origin_x_pixels + half_stroke),
        fmt_num(canvas.window_origin_y_pixels + half_stroke),
        fmt_num(width),
        fmt_num(height),
        fmt_num(radius),
        fmt_num(radius),
        chrome.colors.border.to_hex(),
        fmt_num(border_width),
    );
}

fn truncate_to_display_columns(text: &str, max_columns: usize) -> String {
    let total_width: usize = text.chars().map(|ch| ch.width().unwrap_or(1)).sum();
    if total_width <= max_columns {
        return text.to_owned();
    }

    if max_columns == 1 {
        return String::from("…");
    }

    let budget = max_columns - 1;
    let mut result = String::new();
    let mut used = 0;

    for ch in text.chars() {
        let width = ch.width().unwrap_or(1);
        if used + width > budget {
            break;
        }
        result.push(ch);
        used += width;
    }

    result.push('…');
    result
}

fn escape_xml_text(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn escape_xml_attr(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

pub(super) fn fmt_num(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let canonical = if rounded == 0.0 { 0.0 } else { rounded };
    let formatted = format!("{canonical:.3}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        String::from("0")
    } else {
        trimmed.to_owned()
    }
}

const fn usize_to_f64(value: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "terminal row counts are tiny compared to f64's 2^53 exact integer limit"
    )]
    {
        value as f64
    }
}

fn usize_from_f64_floor(value: f64) -> usize {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }

    let floored = value.floor();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "floored is verified finite and positive and represents a small pixel-to-column count"
    )]
    {
        floored as usize
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use crate::background::{BackgroundSpec, RgbaColor, resolve_canvas_style};
    use crate::cli::{WindowMode, WindowTheme};
    use crate::terminal::{
        CellAttributes, CellStyle, PositionedCell, TerminalColor, TerminalDocument, TerminalRow,
    };
    use crate::theme::load_theme;
    use crate::window::resolve_window_chrome;

    use super::{CellMetrics, SvgFontStack, build_svg, truncate_to_display_columns};

    fn default_metrics() -> CellMetrics {
        CellMetrics::from_font_size_pixels(NonZeroU16::new(14).expect("14 is non-zero"))
    }

    fn cell(column: u16, width_columns: u8, text: &str, style: CellStyle) -> PositionedCell {
        PositionedCell {
            column,
            width_columns,
            text: text.to_owned(),
            style,
        }
    }

    #[test]
    fn emits_deterministic_svg_with_gradient_shadow_coalescing_and_truncation() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &theme.palette)
            .expect("generic dark chrome resolves");
        let background: BackgroundSpec = "linear-gradient(135deg, #667eea, #764ba2)"
            .parse()
            .expect("gradient parses");
        let canvas = resolve_canvas_style(&background, 24, true, &chrome);

        let bold_green = CellStyle {
            foreground: TerminalColor::Ansi(2),
            background: TerminalColor::Default,
            attributes: CellAttributes {
                bold: true,
                ..CellAttributes::default()
            },
        };
        let underlined_red = CellStyle {
            foreground: TerminalColor::Ansi(1),
            background: TerminalColor::Ansi(4),
            attributes: CellAttributes {
                underline: true,
                ..CellAttributes::default()
            },
        };

        let doc = TerminalDocument {
            columns: 16,
            prompt_rows: vec![TerminalRow {
                cells: vec![
                    cell(0, 1, "$", bold_green),
                    cell(1, 1, " ", CellStyle::default()),
                    cell(2, 1, "e", CellStyle::default()),
                    cell(3, 1, "c", CellStyle::default()),
                    cell(4, 1, "h", CellStyle::default()),
                    cell(5, 1, "o", CellStyle::default()),
                ],
            }],
            output_rows: vec![TerminalRow {
                cells: vec![
                    cell(0, 1, "<", underlined_red),
                    cell(1, 1, "&", underlined_red),
                    cell(2, 1, ">", underlined_red),
                    cell(4, 2, "界", CellStyle::default()),
                    cell(6, 1, "\u{e0b0}", CellStyle::default()),
                ],
            }],
            truncated_row_count: 5,
            title: Some(String::from("echo <test> & \"demo\"")),
        };

        let rendered_first = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );
        let rendered_second = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert_eq!(rendered_first.xml, rendered_second.xml);
        assert!(
            rendered_first
                .xml
                .contains("<linearGradient id=\"canvas-backdrop\"")
        );
        assert!(rendered_first.xml.contains("<feDropShadow"));
        assert!(
            rendered_first
                .xml
                .contains("fill=\"url(#canvas-backdrop)\"")
        );
        assert!(rendered_first.xml.contains("&lt;&amp;&gt;"));
        assert!(
            rendered_first
                .xml
                .contains("echo &lt;test&gt; &amp; \"demo\"")
        );
        assert!(
            rendered_first
                .xml
                .contains("<tspan x=\"56.8\" fill=\"#dddddd\">echo</tspan>")
        );
        assert!(rendered_first.xml.contains("… 5 more lines"));
        // Background span of 3 cells (3 * 8.4 = 25.2px) is coalesced into one rect.
        assert!(rendered_first.xml.contains("width=\"25.2\""));
        // Wide char at col 4 (x = 40 + 4 * 8.4 = 73.6) and Nerd glyph at col 6 (x = 40 + 6 * 8.4 = 90.4).
        assert!(
            rendered_first
                .xml
                .contains("<tspan x=\"73.6\" fill=\"#dddddd\">界</tspan>")
        );
        assert!(
            rendered_first
                .xml
                .contains("<tspan x=\"90.4\" fill=\"#dddddd\">\u{e0b0}</tspan>")
        );
    }

    #[test]
    fn omits_backdrop_and_shadow_for_transparent_no_shadow_light_chrome() {
        let theme = load_theme("default-light").expect("bundled light theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &theme.palette)
            .expect("generic light chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);

        let doc = TerminalDocument {
            columns: 8,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: None,
        };

        let rendered = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(!rendered.xml.contains("<feDropShadow"));
        assert!(!rendered.xml.contains("canvas-backdrop"));
        assert!(!rendered.xml.contains("<text"));
        assert!(rendered.xml.contains("fill=\"#ffffff\""));
    }

    #[test]
    fn paints_translucent_solid_backdrop_with_fill_opacity() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Dark, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(
            &BackgroundSpec::Solid(RgbaColor::new(0x10, 0x20, 0x30, 0x80)),
            16,
            false,
            &chrome,
        );

        let doc = TerminalDocument {
            columns: 10,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: None,
        };

        let rendered = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(
            rendered
                .xml
                .contains("fill=\"#102030\" fill-opacity=\"0.502\"")
        );
    }

    #[test]
    fn emits_bounded_srgb_drop_shadow_filter() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Dark, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 24, true, &chrome);
        let doc = TerminalDocument {
            columns: 8,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: None,
        };

        let rendered = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(rendered.xml.contains(
            "<filter id=\"window-shadow\" filterUnits=\"userSpaceOnUse\" x=\"0\" y=\"0\""
        ));
        assert!(
            rendered
                .xml
                .contains("color-interpolation-filters=\"sRGB\"")
        );
    }

    #[test]
    fn emits_vector_primitives_for_box_and_block_cells_while_coalescing_ascii_text() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Dark, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);
        let style = CellStyle::default();

        let doc = TerminalDocument {
            columns: 8,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![
                    cell(0, 1, "─", style),
                    cell(1, 1, "┬", style),
                    cell(2, 1, "─", style),
                    cell(3, 1, "█", style),
                    cell(4, 1, " ", style),
                    cell(5, 1, "o", style),
                    cell(6, 1, "k", style),
                ],
            }],
            truncated_row_count: 0,
            title: None,
        };

        let rendered = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(
            rendered.xml.contains("<path d=\"M"),
            "expected vector path primitives, got:\n{}",
            rendered.xml
        );
        assert!(
            rendered.xml.contains("shape-rendering=\"crispEdges\""),
            "expected crispEdges block primitive, got:\n{}",
            rendered.xml
        );
        assert!(
            rendered
                .xml
                .contains("<tspan x=\"58\" fill=\"#dddddd\">ok</tspan>"),
            "expected adjacent ASCII text coalesced cleanly, got:\n{}",
            rendered.xml
        );
        for ch in ['─', '┬', '█'] {
            assert!(
                !rendered.xml.contains(ch),
                "unexpected raw glyph `{ch}` in SVG:\n{}",
                rendered.xml
            );
        }
    }

    #[test]
    fn truncates_long_window_titles_with_ellipsis() {
        assert_eq!(truncate_to_display_columns("abcdef", 6), "abcdef");
        assert_eq!(truncate_to_display_columns("abcdefghij", 6), "abcde…");
        assert_eq!(truncate_to_display_columns("abcdef", 1), "…");
    }

    #[test]
    fn renders_macos_traffic_lights_semibold_title_and_inner_highlight() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Macos, WindowMode::Auto, &theme.palette)
            .expect("macos dark chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);

        let doc = TerminalDocument {
            columns: 48,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: Some(String::from("cargo test --workspace")),
        };

        let rendered_first = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );
        let rendered_second = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert_eq!(rendered_first.xml, rendered_second.xml);
        assert!(rendered_first.xml.contains("fill=\"#ff5f57\""));
        assert!(rendered_first.xml.contains("fill=\"#febc2e\""));
        assert!(rendered_first.xml.contains("fill=\"#28c840\""));
        assert!(rendered_first.xml.contains("font-weight=\"600\""));
        assert!(rendered_first.xml.contains("id=\"window-title-clip\""));
        assert!(rendered_first.xml.contains("stroke-opacity=\"0.65\""));
    }

    #[test]
    fn renders_windows_flexible_tab_strip_and_flat_no_title_chrome() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Windows, WindowMode::Auto, &theme.palette)
            .expect("windows dark chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);

        // Wide window with long title should expand the active tab past 240px up to 380px.
        let titled_doc = TerminalDocument {
            columns: 72,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: Some(String::from(
                "cargo clippy --workspace --all-targets -- -D warnings",
            )),
        };

        let rendered_titled = build_svg(
            &titled_doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        // Active tab expands to 380px (tab_x=8 -> right=388) rather than stopping at 240px.
        assert!(
            rendered_titled.xml.contains("L 383 6 Q 388 6 388 11"),
            "expected flexible 380px active tab geometry, got:\n{}",
            rendered_titled.xml
        );
        assert!(rendered_titled.xml.contains("id=\"window-title-clip\""));
        assert!(rendered_titled.xml.contains("stroke-opacity=\"0.72\""));
        assert!(rendered_titled.xml.contains("stroke-opacity=\"0.35\""));
        assert!(rendered_titled.xml.contains("rx=\"0.5\""));

        // --no-title switches to a flat Windows 11 titlebar without an empty tab or + | ⌄.
        let untitled_doc = TerminalDocument {
            title: None,
            ..titled_doc
        };
        let rendered_untitled = build_svg(
            &untitled_doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(!rendered_untitled.xml.contains("window-title-clip"));
        assert!(!rendered_untitled.xml.contains("stroke-opacity=\"0.72\""));
        assert!(!rendered_untitled.xml.contains("stroke-opacity=\"0.35\""));
        assert!(rendered_untitled.xml.contains("rx=\"0.5\""));
    }

    #[test]
    fn renders_linux_adwaita_headerbar_with_three_circular_buttons() {
        let theme = load_theme("default-light").expect("bundled light theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Linux, WindowMode::Auto, &theme.palette)
            .expect("linux light chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);

        let doc = TerminalDocument {
            columns: 48,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: Some(String::from("git status")),
        };

        let rendered = build_svg(
            &doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(rendered.xml.contains("rx=\"12\" ry=\"12\""));
        assert!(rendered.xml.contains("r=\"11.5\""));
        assert!(rendered.xml.contains("font-weight=\"700\""));
        assert!(rendered.xml.contains("id=\"window-title-clip\""));
    }

    #[test]
    fn renders_teletype_hardware_bezel_with_snaptty_branding_and_no_title_grooves() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Teletype, WindowMode::Auto, &theme.palette)
            .expect("teletype dark chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);

        let titled_doc = TerminalDocument {
            columns: 52,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow::empty()],
            truncated_row_count: 0,
            title: Some(String::from("snaptty --list-themes")),
        };

        let first = build_svg(
            &titled_doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );
        let second = build_svg(
            &titled_doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert_eq!(first.xml, second.xml);
        assert!(first.xml.contains("id=\"teletype-well-clip\""));
        assert!(first.xml.contains(">SNAPTTY</text>"));
        assert!(first.xml.contains("id=\"window-title-clip\""));
        assert!(first.xml.contains("rx=\"14\" ry=\"14\""));

        let untitled_doc = TerminalDocument {
            title: None,
            ..titled_doc
        };
        let untitled = build_svg(
            &untitled_doc,
            &theme.palette,
            &chrome,
            &canvas,
            default_metrics(),
            &SvgFontStack::new("JetBrains Mono"),
        );

        assert!(!untitled.xml.contains("id=\"window-title-clip\""));
        assert!(untitled.xml.contains("id=\"teletype-well-clip\""));
        assert!(untitled.xml.contains(">SNAPTTY</text>"));
        assert!(
            untitled
                .xml
                .contains("stroke-width=\"1.4\" stroke-linecap=\"round\"")
        );
    }
}
