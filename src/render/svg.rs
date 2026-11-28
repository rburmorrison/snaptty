use std::fmt::Write as _;

use unicode_width::UnicodeWidthChar as _;

use crate::background::{CanvasLayout, CanvasStyle, ResolvedBackdrop, RgbaColor};
use crate::terminal::{PositionedCell, TerminalDocument, TerminalRow};
use crate::theme::{ColorTheme, RgbColor};
use crate::window::{
    ShadowSpec, TitleAlignment, WindowChrome, WindowControlShape, WindowFrameLayout,
};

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
    let _ = writeln!(
        xml,
        "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{radius}\" ry=\"{radius}\" fill=\"{}\" filter=\"url(#window-shadow)\"/>",
        fmt_num(canvas.window_origin_x_pixels),
        fmt_num(canvas.window_origin_y_pixels),
        fmt_num(frame.frame_width_pixels),
        fmt_num(frame.frame_height_pixels),
        chrome.colors.terminal_background.to_hex(),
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

    if titlebar_h > 0.0 {
        let _ = writeln!(
            xml,
            "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
            fmt_num(win_x),
            fmt_num(win_y),
            fmt_num(win_w),
            fmt_num(titlebar_h),
            chrome.colors.titlebar_background.to_hex(),
        );

        let divider_y = fmt_num(win_y + titlebar_h);
        let _ = writeln!(
            xml,
            "    <line x1=\"{}\" y1=\"{divider_y}\" x2=\"{}\" y2=\"{divider_y}\" stroke=\"{}\" stroke-width=\"1\"/>",
            fmt_num(win_x),
            fmt_num(win_x + win_w),
            chrome.colors.titlebar_divider.to_hex(),
        );

        emit_window_controls(xml, win_x, win_y, chrome);

        if let Some(title) = document.title.as_deref() {
            emit_window_title(xml, title, win_x, win_y, chrome, frame, metrics, font_stack);
        }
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

    let viewport_x = win_x + frame.viewport_origin_x_pixels;
    let viewport_y = win_y + frame.viewport_origin_y_pixels;
    let font_family_attr = escape_xml_attr(&font_stack.to_css_font_family());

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

fn emit_window_controls(xml: &mut String, win_x: f64, win_y: f64, chrome: &WindowChrome) {
    for control in &chrome.controls {
        match control {
            WindowControlShape::Circle {
                center_x_pixels,
                center_y_pixels,
                radius_pixels,
                fill,
                stroke,
            } => {
                let stroke_attr = stroke.map_or_else(String::new, |stroke_color| {
                    format!(" stroke=\"{}\" stroke-width=\"1\"", stroke_color.to_hex())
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
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "title layout needs string, origin, chrome, frame, metrics, and font stack"
)]
fn emit_window_title(
    xml: &mut String,
    title: &str,
    win_x: f64,
    win_y: f64,
    chrome: &WindowChrome,
    frame: WindowFrameLayout,
    metrics: CellMetrics,
    font_stack: &SvgFontStack,
) {
    if title.is_empty() {
        return;
    }

    let title_font_size = (metrics.font_size_pixels * TITLE_SIZE_SCALE)
        .clamp(TITLE_MIN_SIZE_PIXELS, TITLE_MAX_SIZE_PIXELS);
    let char_width = title_font_size * TITLE_CHAR_WIDTH_RATIO;
    let side_inset = chrome.metrics.titlebar_horizontal_padding_pixels;
    let available_width = 2.0_f64
        .mul_add(-side_inset, frame.frame_width_pixels)
        .max(0.0);
    let max_columns = usize_from_f64_floor(available_width / char_width);
    if max_columns == 0 {
        return;
    }

    let display_title = truncate_to_display_columns(title, max_columns);
    if display_title.is_empty() {
        return;
    }

    let baseline_y = title_font_size.mul_add(
        0.35,
        chrome.metrics.titlebar_height_pixels.mul_add(0.5, win_y),
    );
    let (anchor_attr, x_pixels) = match chrome.title_alignment {
        TitleAlignment::Centered => ("middle", frame.frame_width_pixels.mul_add(0.5, win_x)),
        TitleAlignment::Left => ("start", win_x + side_inset),
    };

    let _ = writeln!(
        xml,
        "    <text x=\"{}\" y=\"{}\" text-anchor=\"{anchor_attr}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"500\" fill=\"{}\">{}</text>",
        fmt_num(x_pixels),
        fmt_num(baseline_y),
        escape_xml_attr(&font_stack.to_css_font_family()),
        fmt_num(title_font_size),
        chrome.colors.title_text.to_hex(),
        escape_xml_text(&display_title),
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
    let mut row_index: usize = 0;

    for row in document
        .prompt_rows
        .iter()
        .chain(document.output_rows.iter())
    {
        let row_top_y = usize_to_f64(row_index).mul_add(metrics.cell_height_pixels, viewport_y);
        emit_single_row(
            xml,
            row,
            theme,
            viewport_x,
            row_top_y,
            metrics,
            font_family_attr,
        );
        row_index += 1;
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

fn emit_single_row(
    xml: &mut String,
    row: &TerminalRow,
    theme: &ColorTheme,
    viewport_x: f64,
    row_top_y: f64,
    metrics: CellMetrics,
    font_family_attr: &str,
) {
    if row.is_empty() {
        return;
    }

    let resolved_cells: Vec<(&PositionedCell, ResolvedCellColors)> = row
        .cells
        .iter()
        .map(|cell| (cell, resolve_cell_colors(&cell.style, theme)))
        .collect();

    emit_row_backgrounds(xml, &resolved_cells, viewport_x, row_top_y, metrics);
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
    Text,
}

fn classify_cell_glyph(cell: &PositionedCell, colors: ResolvedCellColors) -> CellGlyphKind {
    if !colors.draw_text || cell.text == " " {
        CellGlyphKind::Skip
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
            CellGlyphKind::Skip => continue,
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

    chars.next().is_none() && (ch.is_ascii_graphic() || ('\u{2500}'..='\u{259F}').contains(&ch))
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

fn fmt_num(value: f64) -> String {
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
    fn coalesces_box_drawing_and_block_element_runs() {
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Dark, &theme.palette)
            .expect("chrome resolves");
        let canvas = resolve_canvas_style(&BackgroundSpec::Transparent, 0, false, &chrome);
        let style = CellStyle::default();

        let doc = TerminalDocument {
            columns: 5,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![
                    cell(0, 1, "─", style),
                    cell(1, 1, "─", style),
                    cell(2, 1, "┬", style),
                    cell(3, 1, "─", style),
                    cell(4, 1, "█", style),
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
            rendered
                .xml
                .contains("<tspan x=\"16\" fill=\"#dddddd\">──┬─█</tspan>"),
            "expected box-drawing glyphs coalesced into one tspan, got:\n{}",
            rendered.xml
        );
    }

    #[test]
    fn truncates_long_window_titles_with_ellipsis() {
        assert_eq!(truncate_to_display_columns("abcdef", 6), "abcdef");
        assert_eq!(truncate_to_display_columns("abcdefghij", 6), "abcde…");
        assert_eq!(truncate_to_display_columns("abcdef", 1), "…");
    }
}
