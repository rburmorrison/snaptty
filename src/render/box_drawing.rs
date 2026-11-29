use std::fmt::Write as _;

use crate::theme::RgbColor;

use super::color::ResolvedCellColors;
use super::svg::fmt_num;
use super::types::CellMetrics;

const LIGHT_STROKE_SCALE: f64 = 0.085;
const MIN_LIGHT_STROKE_PIXELS: f64 = 1.0;
const DASH_DUTY_CYCLE: f64 = 0.6;
const DASH_LEADING_MARGIN_FRACTION: f64 = 0.2;

const SHADE_LIGHT_OPACITY: f64 = 0.25;
const SHADE_MEDIUM_OPACITY: f64 = 0.50;
const SHADE_DARK_OPACITY: f64 = 0.75;

const QUADRANT_UPPER_LEFT: u8 = 0b0001;
const QUADRANT_UPPER_RIGHT: u8 = 0b0010;
const QUADRANT_LOWER_LEFT: u8 = 0b0100;
const QUADRANT_LOWER_RIGHT: u8 = 0b1000;

/// Returns the Unicode character if `text` is a single Box Drawing or Block Element glyph
/// (`U+2500`..=`U+259F`).
pub(super) fn box_or_block_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_none() && ('\u{2500}'..='\u{259F}').contains(&ch) {
        Some(ch)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PathBucket {
    color: RgbColor,
    opacity_bits: u64,
    commands: String,
}

impl PathBucket {
    const fn new(color: RgbColor, opacity_bits: u64) -> Self {
        Self {
            color,
            opacity_bits,
            commands: String::new(),
        }
    }

    const fn opacity(&self) -> f64 {
        f64::from_bits(self.opacity_bits)
    }
}

/// Cross-row batch of SVG vector primitives for Unicode Box Drawing and Block Elements
/// (`U+2500`–`U+259F`), grouped by rendering mode, color, and effective opacity.
#[derive(Debug, Clone, Default)]
pub(super) struct BoxDrawingBatch {
    crisp_fills: Vec<PathBucket>,
    smooth_fills: Vec<PathBucket>,
    smooth_strokes: Vec<PathBucket>,
}

impl BoxDrawingBatch {
    pub(super) const fn new() -> Self {
        Self {
            crisp_fills: Vec::new(),
            smooth_fills: Vec::new(),
            smooth_strokes: Vec::new(),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "cell geometry and resolved colors come directly from row layout"
    )]
    pub(super) fn push_cell(
        &mut self,
        ch: char,
        left_pixels: f64,
        top_pixels: f64,
        width_pixels: f64,
        height_pixels: f64,
        metrics: CellMetrics,
        colors: ResolvedCellColors,
    ) {
        if !colors.draw_text || width_pixels <= 0.0 || height_pixels <= 0.0 {
            return;
        }

        let Some(kind) = classify_primitive(ch) else {
            return;
        };

        let cell = CellRect::new(left_pixels, top_pixels, width_pixels, height_pixels);
        let strokes = StrokeSpec::from_metrics(metrics, cell);
        let color = colors.foreground;
        let base_opacity = colors.foreground_opacity;

        match kind {
            PrimitiveKind::Block(block) => {
                let effective_opacity = block.opacity_multiplier() * base_opacity;
                let commands = bucket_commands(&mut self.crisp_fills, color, effective_opacity);
                emit_block_element(commands, block, cell);
            }
            PrimitiveKind::Orthogonal(arms) => {
                let commands = bucket_commands(&mut self.smooth_fills, color, base_opacity);
                if arms.has_double() {
                    emit_double_or_mixed_arms(commands, arms, cell, strokes);
                } else {
                    emit_light_heavy_arms(commands, arms, cell, strokes);
                }
            }
            PrimitiveKind::Dashed(dashed) => {
                let commands = bucket_commands(&mut self.smooth_fills, color, base_opacity);
                emit_dashed_line(commands, dashed, cell, strokes);
            }
            PrimitiveKind::RoundedCorner(corner) => {
                let commands = bucket_commands(&mut self.smooth_strokes, color, base_opacity);
                emit_rounded_corner(commands, corner, cell);
            }
            PrimitiveKind::Diagonal(diagonal) => {
                let commands = bucket_commands(&mut self.smooth_fills, color, base_opacity);
                emit_diagonal(commands, diagonal, cell, strokes.light_width);
            }
        }
    }

    pub(super) fn emit_svg(&self, xml: &mut String, metrics: CellMetrics) {
        for bucket in &self.crisp_fills {
            emit_fill_path(xml, bucket, true);
        }

        for bucket in &self.smooth_fills {
            emit_fill_path(xml, bucket, false);
        }

        let stroke_width = fmt_num(light_stroke_width(metrics));
        for bucket in &self.smooth_strokes {
            emit_stroke_path(xml, bucket, &stroke_width);
        }
    }
}

fn bucket_commands(buckets: &mut Vec<PathBucket>, color: RgbColor, opacity: f64) -> &mut String {
    let opacity_bits = opacity.clamp(0.0, 1.0).to_bits();
    if let Some(existing_index) = buckets
        .iter()
        .position(|bucket| bucket.color == color && bucket.opacity_bits == opacity_bits)
    {
        return &mut buckets[existing_index].commands;
    }

    buckets.push(PathBucket::new(color, opacity_bits));
    let last_index = buckets.len() - 1;
    &mut buckets[last_index].commands
}

fn emit_fill_path(xml: &mut String, bucket: &PathBucket, crisp_edges: bool) {
    if bucket.commands.is_empty() {
        return;
    }

    let opacity_attr = format_opacity_attr("fill-opacity", bucket.opacity());
    let shape_attr = if crisp_edges {
        " shape-rendering=\"crispEdges\""
    } else {
        ""
    };

    let _ = writeln!(
        xml,
        "    <path d=\"{}\" fill=\"{}\"{opacity_attr}{shape_attr}/>",
        bucket.commands,
        bucket.color.to_hex(),
    );
}

fn emit_stroke_path(xml: &mut String, bucket: &PathBucket, stroke_width: &str) {
    if bucket.commands.is_empty() {
        return;
    }

    let opacity_attr = format_opacity_attr("stroke-opacity", bucket.opacity());
    let _ = writeln!(
        xml,
        "    <path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{stroke_width}\" stroke-linecap=\"butt\"{opacity_attr}/>",
        bucket.commands,
        bucket.color.to_hex(),
    );
}

fn format_opacity_attr(attr_name: &str, opacity: f64) -> String {
    if opacity < 1.0 {
        format!(" {attr_name}=\"{}\"", fmt_num(opacity))
    } else {
        String::new()
    }
}

#[derive(Debug, Clone, Copy)]
struct CellRect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    cx: f64,
    cy: f64,
    width: f64,
    height: f64,
}

impl CellRect {
    fn new(x0: f64, y0: f64, width: f64, height: f64) -> Self {
        Self {
            x0,
            y0,
            x1: x0 + width,
            y1: y0 + height,
            cx: width.mul_add(0.5, x0),
            cy: height.mul_add(0.5, y0),
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct StrokeSpec {
    light_width: f64,
    heavy_width: f64,
    double_offset: f64,
}

impl StrokeSpec {
    fn from_metrics(metrics: CellMetrics, cell: CellRect) -> Self {
        let light_width = light_stroke_width(metrics);
        let heavy_width = light_width * 2.0;
        let max_offset = (cell.width * 0.25).min(cell.height * 0.25);
        let double_offset = light_width.min(max_offset);

        Self {
            light_width,
            heavy_width,
            double_offset,
        }
    }

    const fn width_for(self, weight: ArmWeight) -> f64 {
        match weight {
            ArmWeight::None => 0.0,
            ArmWeight::Light | ArmWeight::Double => self.light_width,
            ArmWeight::Heavy => self.heavy_width,
        }
    }

    fn half_width_for(self, weight: ArmWeight) -> f64 {
        self.width_for(weight) * 0.5
    }
}

fn light_stroke_width(metrics: CellMetrics) -> f64 {
    (metrics.font_size_pixels * LIGHT_STROKE_SCALE).max(MIN_LIGHT_STROKE_PIXELS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArmWeight {
    None,
    Light,
    Heavy,
    Double,
}

impl ArmWeight {
    const fn is_present(self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OrthogonalArms {
    up: ArmWeight,
    right: ArmWeight,
    down: ArmWeight,
    left: ArmWeight,
}

impl OrthogonalArms {
    const fn new(up: ArmWeight, right: ArmWeight, down: ArmWeight, left: ArmWeight) -> Self {
        Self {
            up,
            right,
            down,
            left,
        }
    }

    const fn has_double(self) -> bool {
        matches!(self.up, ArmWeight::Double)
            || matches!(self.right, ArmWeight::Double)
            || matches!(self.down, ArmWeight::Double)
            || matches!(self.left, ArmWeight::Double)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DashOrientation {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DashedLine {
    orientation: DashOrientation,
    dash_count: u8,
    heavy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RoundedCorner {
    DownRight,
    DownLeft,
    UpLeft,
    UpRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiagonalKind {
    UpperRightToLowerLeft,
    UpperLeftToLowerRight,
    Cross,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockElement {
    Full,
    UpperHalf,
    LowerEighths(u8),
    LeftEighths(u8),
    RightHalf,
    UpperOneEighth,
    RightOneEighth,
    ShadeLight,
    ShadeMedium,
    ShadeDark,
    Quadrants(u8),
}

impl BlockElement {
    const fn opacity_multiplier(self) -> f64 {
        match self {
            Self::ShadeLight => SHADE_LIGHT_OPACITY,
            Self::ShadeMedium => SHADE_MEDIUM_OPACITY,
            Self::ShadeDark => SHADE_DARK_OPACITY,
            _ => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrimitiveKind {
    Orthogonal(OrthogonalArms),
    Dashed(DashedLine),
    RoundedCorner(RoundedCorner),
    Diagonal(DiagonalKind),
    Block(BlockElement),
}

const fn classify_primitive(ch: char) -> Option<PrimitiveKind> {
    match ch {
        '\u{2504}'..='\u{250B}' | '\u{254C}'..='\u{254F}' => classify_dashed(ch),
        '\u{2500}'..='\u{252B}' => classify_lines_corners_vertical_tees(ch),
        '\u{252C}'..='\u{254B}' => classify_horizontal_tees_and_crossings(ch),
        '\u{2550}'..='\u{257F}' => classify_double_arc_diagonal_or_half(ch),
        '\u{2580}'..='\u{259F}' => Some(PrimitiveKind::Block(classify_block_element(ch))),
        _ => None,
    }
}

const fn classify_dashed(ch: char) -> Option<PrimitiveKind> {
    use DashOrientation::{Horizontal, Vertical};

    let dashed = match ch {
        '\u{2504}' => DashedLine {
            orientation: Horizontal,
            dash_count: 3,
            heavy: false,
        },
        '\u{2505}' => DashedLine {
            orientation: Horizontal,
            dash_count: 3,
            heavy: true,
        },
        '\u{2506}' => DashedLine {
            orientation: Vertical,
            dash_count: 3,
            heavy: false,
        },
        '\u{2507}' => DashedLine {
            orientation: Vertical,
            dash_count: 3,
            heavy: true,
        },
        '\u{2508}' => DashedLine {
            orientation: Horizontal,
            dash_count: 4,
            heavy: false,
        },
        '\u{2509}' => DashedLine {
            orientation: Horizontal,
            dash_count: 4,
            heavy: true,
        },
        '\u{250A}' => DashedLine {
            orientation: Vertical,
            dash_count: 4,
            heavy: false,
        },
        '\u{250B}' => DashedLine {
            orientation: Vertical,
            dash_count: 4,
            heavy: true,
        },
        '\u{254C}' => DashedLine {
            orientation: Horizontal,
            dash_count: 2,
            heavy: false,
        },
        '\u{254D}' => DashedLine {
            orientation: Horizontal,
            dash_count: 2,
            heavy: true,
        },
        '\u{254E}' => DashedLine {
            orientation: Vertical,
            dash_count: 2,
            heavy: false,
        },
        '\u{254F}' => DashedLine {
            orientation: Vertical,
            dash_count: 2,
            heavy: true,
        },
        _ => return None,
    };

    Some(PrimitiveKind::Dashed(dashed))
}

const fn classify_lines_corners_vertical_tees(ch: char) -> Option<PrimitiveKind> {
    use ArmWeight::{Heavy as H, Light as L, None as N};

    let arms = match ch {
        '\u{2500}' => OrthogonalArms::new(N, L, N, L),
        '\u{2501}' => OrthogonalArms::new(N, H, N, H),
        '\u{2502}' => OrthogonalArms::new(L, N, L, N),
        '\u{2503}' => OrthogonalArms::new(H, N, H, N),

        '\u{250C}' => OrthogonalArms::new(N, L, L, N),
        '\u{250D}' => OrthogonalArms::new(N, H, L, N),
        '\u{250E}' => OrthogonalArms::new(N, L, H, N),
        '\u{250F}' => OrthogonalArms::new(N, H, H, N),

        '\u{2510}' => OrthogonalArms::new(N, N, L, L),
        '\u{2511}' => OrthogonalArms::new(N, N, L, H),
        '\u{2512}' => OrthogonalArms::new(N, N, H, L),
        '\u{2513}' => OrthogonalArms::new(N, N, H, H),

        '\u{2514}' => OrthogonalArms::new(L, L, N, N),
        '\u{2515}' => OrthogonalArms::new(L, H, N, N),
        '\u{2516}' => OrthogonalArms::new(H, L, N, N),
        '\u{2517}' => OrthogonalArms::new(H, H, N, N),

        '\u{2518}' => OrthogonalArms::new(L, N, N, L),
        '\u{2519}' => OrthogonalArms::new(L, N, N, H),
        '\u{251A}' => OrthogonalArms::new(H, N, N, L),
        '\u{251B}' => OrthogonalArms::new(H, N, N, H),

        '\u{251C}' => OrthogonalArms::new(L, L, L, N),
        '\u{251D}' => OrthogonalArms::new(L, H, L, N),
        '\u{251E}' => OrthogonalArms::new(H, L, L, N),
        '\u{251F}' => OrthogonalArms::new(L, L, H, N),
        '\u{2520}' => OrthogonalArms::new(H, L, H, N),
        '\u{2521}' => OrthogonalArms::new(H, H, L, N),
        '\u{2522}' => OrthogonalArms::new(L, H, H, N),
        '\u{2523}' => OrthogonalArms::new(H, H, H, N),

        '\u{2524}' => OrthogonalArms::new(L, N, L, L),
        '\u{2525}' => OrthogonalArms::new(L, N, L, H),
        '\u{2526}' => OrthogonalArms::new(H, N, L, L),
        '\u{2527}' => OrthogonalArms::new(L, N, H, L),
        '\u{2528}' => OrthogonalArms::new(H, N, H, L),
        '\u{2529}' => OrthogonalArms::new(H, N, L, H),
        '\u{252A}' => OrthogonalArms::new(L, N, H, H),
        '\u{252B}' => OrthogonalArms::new(H, N, H, H),
        _ => return None,
    };

    Some(PrimitiveKind::Orthogonal(arms))
}

const fn classify_horizontal_tees_and_crossings(ch: char) -> Option<PrimitiveKind> {
    use ArmWeight::{Heavy as H, Light as L, None as N};

    let arms = match ch {
        '\u{252C}' => OrthogonalArms::new(N, L, L, L),
        '\u{252D}' => OrthogonalArms::new(N, L, L, H),
        '\u{252E}' => OrthogonalArms::new(N, H, L, L),
        '\u{252F}' => OrthogonalArms::new(N, H, L, H),
        '\u{2530}' => OrthogonalArms::new(N, L, H, L),
        '\u{2531}' => OrthogonalArms::new(N, L, H, H),
        '\u{2532}' => OrthogonalArms::new(N, H, H, L),
        '\u{2533}' => OrthogonalArms::new(N, H, H, H),

        '\u{2534}' => OrthogonalArms::new(L, L, N, L),
        '\u{2535}' => OrthogonalArms::new(L, L, N, H),
        '\u{2536}' => OrthogonalArms::new(L, H, N, L),
        '\u{2537}' => OrthogonalArms::new(L, H, N, H),
        '\u{2538}' => OrthogonalArms::new(H, L, N, L),
        '\u{2539}' => OrthogonalArms::new(H, L, N, H),
        '\u{253A}' => OrthogonalArms::new(H, H, N, L),
        '\u{253B}' => OrthogonalArms::new(H, H, N, H),

        '\u{253C}' => OrthogonalArms::new(L, L, L, L),
        '\u{253D}' => OrthogonalArms::new(L, L, L, H),
        '\u{253E}' => OrthogonalArms::new(L, H, L, L),
        '\u{253F}' => OrthogonalArms::new(L, H, L, H),
        '\u{2540}' => OrthogonalArms::new(H, L, L, L),
        '\u{2541}' => OrthogonalArms::new(L, L, H, L),
        '\u{2542}' => OrthogonalArms::new(H, L, H, L),
        '\u{2543}' => OrthogonalArms::new(H, L, L, H),
        '\u{2544}' => OrthogonalArms::new(H, H, L, L),
        '\u{2545}' => OrthogonalArms::new(L, L, H, H),
        '\u{2546}' => OrthogonalArms::new(L, H, H, L),
        '\u{2547}' => OrthogonalArms::new(H, H, L, H),
        '\u{2548}' => OrthogonalArms::new(L, H, H, H),
        '\u{2549}' => OrthogonalArms::new(H, L, H, H),
        '\u{254A}' => OrthogonalArms::new(H, H, H, L),
        '\u{254B}' => OrthogonalArms::new(H, H, H, H),
        _ => return None,
    };

    Some(PrimitiveKind::Orthogonal(arms))
}

const fn classify_double_arc_diagonal_or_half(ch: char) -> Option<PrimitiveKind> {
    use ArmWeight::{Double as D, Heavy as H, Light as L, None as N};

    let kind = match ch {
        '\u{2550}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, D, N, D)),
        '\u{2551}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, N, D, N)),
        '\u{2552}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, D, L, N)),
        '\u{2553}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, L, D, N)),
        '\u{2554}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, D, D, N)),
        '\u{2555}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, L, D)),
        '\u{2556}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, D, L)),
        '\u{2557}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, D, D)),
        '\u{2558}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, D, N, N)),
        '\u{2559}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, L, N, N)),
        '\u{255A}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, D, N, N)),
        '\u{255B}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, N, N, D)),
        '\u{255C}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, N, N, L)),
        '\u{255D}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, N, N, D)),
        '\u{255E}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, D, L, N)),
        '\u{255F}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, L, D, N)),
        '\u{2560}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, D, D, N)),
        '\u{2561}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, N, L, D)),
        '\u{2562}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, N, D, L)),
        '\u{2563}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, N, D, D)),
        '\u{2564}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, D, L, D)),
        '\u{2565}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, L, D, L)),
        '\u{2566}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, D, D, D)),
        '\u{2567}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, D, N, D)),
        '\u{2568}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, L, N, L)),
        '\u{2569}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, D, N, D)),
        '\u{256A}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, D, L, D)),
        '\u{256B}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, L, D, L)),
        '\u{256C}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(D, D, D, D)),

        '\u{256D}' => PrimitiveKind::RoundedCorner(RoundedCorner::DownRight),
        '\u{256E}' => PrimitiveKind::RoundedCorner(RoundedCorner::DownLeft),
        '\u{256F}' => PrimitiveKind::RoundedCorner(RoundedCorner::UpLeft),
        '\u{2570}' => PrimitiveKind::RoundedCorner(RoundedCorner::UpRight),

        '\u{2571}' => PrimitiveKind::Diagonal(DiagonalKind::UpperRightToLowerLeft),
        '\u{2572}' => PrimitiveKind::Diagonal(DiagonalKind::UpperLeftToLowerRight),
        '\u{2573}' => PrimitiveKind::Diagonal(DiagonalKind::Cross),

        '\u{2574}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, N, L)),
        '\u{2575}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, N, N, N)),
        '\u{2576}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, L, N, N)),
        '\u{2577}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, L, N)),
        '\u{2578}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, N, H)),
        '\u{2579}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(H, N, N, N)),
        '\u{257A}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, H, N, N)),
        '\u{257B}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, N, H, N)),
        '\u{257C}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, H, N, L)),
        '\u{257D}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(L, N, H, N)),
        '\u{257E}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(N, L, N, H)),
        '\u{257F}' => PrimitiveKind::Orthogonal(OrthogonalArms::new(H, N, L, N)),
        _ => return None,
    };

    Some(kind)
}

const fn classify_block_element(ch: char) -> BlockElement {
    match ch {
        '\u{2580}' => BlockElement::UpperHalf,
        '\u{2581}' => BlockElement::LowerEighths(1),
        '\u{2582}' => BlockElement::LowerEighths(2),
        '\u{2583}' => BlockElement::LowerEighths(3),
        '\u{2584}' => BlockElement::LowerEighths(4),
        '\u{2585}' => BlockElement::LowerEighths(5),
        '\u{2586}' => BlockElement::LowerEighths(6),
        '\u{2587}' => BlockElement::LowerEighths(7),
        '\u{2589}' => BlockElement::LeftEighths(7),
        '\u{258A}' => BlockElement::LeftEighths(6),
        '\u{258B}' => BlockElement::LeftEighths(5),
        '\u{258C}' => BlockElement::LeftEighths(4),
        '\u{258D}' => BlockElement::LeftEighths(3),
        '\u{258E}' => BlockElement::LeftEighths(2),
        '\u{258F}' => BlockElement::LeftEighths(1),
        '\u{2590}' => BlockElement::RightHalf,
        '\u{2591}' => BlockElement::ShadeLight,
        '\u{2592}' => BlockElement::ShadeMedium,
        '\u{2593}' => BlockElement::ShadeDark,
        '\u{2594}' => BlockElement::UpperOneEighth,
        '\u{2595}' => BlockElement::RightOneEighth,
        '\u{2596}' => BlockElement::Quadrants(QUADRANT_LOWER_LEFT),
        '\u{2597}' => BlockElement::Quadrants(QUADRANT_LOWER_RIGHT),
        '\u{2598}' => BlockElement::Quadrants(QUADRANT_UPPER_LEFT),
        '\u{2599}' => BlockElement::Quadrants(
            QUADRANT_UPPER_LEFT | QUADRANT_LOWER_LEFT | QUADRANT_LOWER_RIGHT,
        ),
        '\u{259A}' => BlockElement::Quadrants(QUADRANT_UPPER_LEFT | QUADRANT_LOWER_RIGHT),
        '\u{259B}' => BlockElement::Quadrants(
            QUADRANT_UPPER_LEFT | QUADRANT_UPPER_RIGHT | QUADRANT_LOWER_LEFT,
        ),
        '\u{259C}' => BlockElement::Quadrants(
            QUADRANT_UPPER_LEFT | QUADRANT_UPPER_RIGHT | QUADRANT_LOWER_RIGHT,
        ),
        '\u{259D}' => BlockElement::Quadrants(QUADRANT_UPPER_RIGHT),
        '\u{259E}' => BlockElement::Quadrants(QUADRANT_UPPER_RIGHT | QUADRANT_LOWER_LEFT),
        '\u{259F}' => BlockElement::Quadrants(
            QUADRANT_UPPER_RIGHT | QUADRANT_LOWER_LEFT | QUADRANT_LOWER_RIGHT,
        ),
        _ => BlockElement::Full,
    }
}

fn append_rect(commands: &mut String, x: f64, y: f64, width: f64, height: f64) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }

    if !commands.is_empty() {
        commands.push(' ');
    }

    let _ = write!(
        commands,
        "M{} {}h{}v{}h{}Z",
        fmt_num(x),
        fmt_num(y),
        fmt_num(width),
        fmt_num(height),
        fmt_num(-width),
    );
}

fn append_rect_bounds(commands: &mut String, x0: f64, y0: f64, x1: f64, y1: f64) {
    append_rect(commands, x0, y0, x1 - x0, y1 - y0);
}

fn emit_light_heavy_arms(
    commands: &mut String,
    arms: OrthogonalArms,
    cell: CellRect,
    strokes: StrokeSpec,
) {
    let horiz_half = strokes
        .half_width_for(arms.left)
        .max(strokes.half_width_for(arms.right));
    let vert_half = strokes
        .half_width_for(arms.up)
        .max(strokes.half_width_for(arms.down));

    if arms.up.is_present() {
        let half = strokes.half_width_for(arms.up);
        append_rect_bounds(
            commands,
            cell.cx - half,
            cell.y0,
            cell.cx + half,
            cell.cy + horiz_half,
        );
    }

    if arms.down.is_present() {
        let half = strokes.half_width_for(arms.down);
        append_rect_bounds(
            commands,
            cell.cx - half,
            cell.cy - horiz_half,
            cell.cx + half,
            cell.y1,
        );
    }

    if arms.left.is_present() {
        let half = strokes.half_width_for(arms.left);
        append_rect_bounds(
            commands,
            cell.x0,
            cell.cy - half,
            cell.cx + vert_half,
            cell.cy + half,
        );
    }

    if arms.right.is_present() {
        let half = strokes.half_width_for(arms.right);
        append_rect_bounds(
            commands,
            cell.cx - vert_half,
            cell.cy - half,
            cell.x1,
            cell.cy + half,
        );
    }
}

fn emit_double_or_mixed_arms(
    commands: &mut String,
    arms: OrthogonalArms,
    cell: CellRect,
    strokes: StrokeSpec,
) {
    let half = strokes.light_width * 0.5;
    let offset = strokes.double_offset;

    let has_up = arms.up.is_present();
    let has_right = arms.right.is_present();
    let has_down = arms.down.is_present();
    let has_left = arms.left.is_present();

    let vert_double =
        matches!(arms.up, ArmWeight::Double) || matches!(arms.down, ArmWeight::Double);
    let horiz_double =
        matches!(arms.left, ArmWeight::Double) || matches!(arms.right, ArmWeight::Double);

    if horiz_double {
        emit_rail_pair(commands, RailAxis::Horizontal, cell, half, offset, arms);
    } else if has_left || has_right {
        emit_single_crossing_double(
            commands,
            RailAxis::Horizontal,
            cell,
            half,
            offset,
            has_left,
            has_right,
            has_up && has_down,
        );
    }

    if vert_double {
        emit_rail_pair(commands, RailAxis::Vertical, cell, half, offset, arms);
    } else if has_up || has_down {
        emit_single_crossing_double(
            commands,
            RailAxis::Vertical,
            cell,
            half,
            offset,
            has_up,
            has_down,
            has_left && has_right,
        );
    }
}

#[derive(Debug, Clone, Copy)]
enum RailAxis {
    Horizontal,
    Vertical,
}

fn emit_rail_pair(
    commands: &mut String,
    axis: RailAxis,
    cell: CellRect,
    half: f64,
    offset: f64,
    arms: OrthogonalArms,
) {
    let (center_axis, start_edge, end_edge, center_perp) = match axis {
        RailAxis::Horizontal => (cell.cx, cell.x0, cell.x1, cell.cy),
        RailAxis::Vertical => (cell.cy, cell.y0, cell.y1, cell.cx),
    };
    let (has_neg, has_pos, has_perp_neg, has_perp_pos, perp_is_double) = match axis {
        RailAxis::Horizontal => (
            arms.left.is_present(),
            arms.right.is_present(),
            arms.up.is_present(),
            arms.down.is_present(),
            matches!(arms.up, ArmWeight::Double) || matches!(arms.down, ArmWeight::Double),
        ),
        RailAxis::Vertical => (
            arms.up.is_present(),
            arms.down.is_present(),
            arms.left.is_present(),
            arms.right.is_present(),
            matches!(arms.left, ArmWeight::Double) || matches!(arms.right, ArmWeight::Double),
        ),
    };

    for (rail_sign, has_adjacent_perp) in [(-1.0_f64, has_perp_neg), (1.0_f64, has_perp_pos)] {
        let rail_center = rail_sign.mul_add(offset, center_perp);
        let rail_min = rail_center - half;
        let rail_max = rail_center + half;

        if has_neg {
            let neg_end = double_rail_neg_end(
                center_axis,
                half,
                offset,
                has_pos,
                has_adjacent_perp,
                perp_is_double,
            );
            emit_axis_aligned_rect(commands, axis, start_edge, neg_end, rail_min, rail_max);
        }

        if has_pos {
            let pos_start = double_rail_pos_start(
                center_axis,
                half,
                offset,
                has_neg,
                has_adjacent_perp,
                perp_is_double,
            );
            emit_axis_aligned_rect(commands, axis, pos_start, end_edge, rail_min, rail_max);
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "single-line arm meeting perpendicular double rails needs both direction flags"
)]
fn emit_single_crossing_double(
    commands: &mut String,
    axis: RailAxis,
    cell: CellRect,
    half: f64,
    offset: f64,
    has_neg: bool,
    has_pos: bool,
    perp_runs_through: bool,
) {
    let (center_axis, start_edge, end_edge, center_perp) = match axis {
        RailAxis::Horizontal => (cell.cx, cell.x0, cell.x1, cell.cy),
        RailAxis::Vertical => (cell.cy, cell.y0, cell.y1, cell.cx),
    };
    let rail_min = center_perp - half;
    let rail_max = center_perp + half;

    if has_neg {
        let neg_end = if has_pos {
            center_axis
        } else if perp_runs_through {
            center_axis - offset + half
        } else {
            center_axis + offset + half
        };
        emit_axis_aligned_rect(commands, axis, start_edge, neg_end, rail_min, rail_max);
    }

    if has_pos {
        let pos_start = if has_neg {
            center_axis
        } else if perp_runs_through {
            center_axis + offset - half
        } else {
            center_axis - offset - half
        };
        emit_axis_aligned_rect(commands, axis, pos_start, end_edge, rail_min, rail_max);
    }
}

fn double_rail_neg_end(
    center: f64,
    half: f64,
    offset: f64,
    has_opposite: bool,
    has_adjacent_perp: bool,
    perp_is_double: bool,
) -> f64 {
    if perp_is_double {
        if has_adjacent_perp {
            center - offset + half
        } else if has_opposite {
            center
        } else {
            center + offset + half
        }
    } else if has_opposite {
        center
    } else {
        center + half
    }
}

fn double_rail_pos_start(
    center: f64,
    half: f64,
    offset: f64,
    has_opposite: bool,
    has_adjacent_perp: bool,
    perp_is_double: bool,
) -> f64 {
    if perp_is_double {
        if has_adjacent_perp {
            center + offset - half
        } else if has_opposite {
            center
        } else {
            center - offset - half
        }
    } else if has_opposite {
        center
    } else {
        center - half
    }
}

fn emit_axis_aligned_rect(
    commands: &mut String,
    axis: RailAxis,
    axis_min: f64,
    axis_max: f64,
    perp_min: f64,
    perp_max: f64,
) {
    match axis {
        RailAxis::Horizontal => {
            append_rect_bounds(commands, axis_min, perp_min, axis_max, perp_max);
        }
        RailAxis::Vertical => append_rect_bounds(commands, perp_min, axis_min, perp_max, axis_max),
    }
}

fn emit_dashed_line(
    commands: &mut String,
    dashed: DashedLine,
    cell: CellRect,
    strokes: StrokeSpec,
) {
    let thickness = if dashed.heavy {
        strokes.heavy_width
    } else {
        strokes.light_width
    };
    let half = thickness * 0.5;
    let count = usize::from(dashed.dash_count);
    let count_f64 = f64::from(dashed.dash_count);

    match dashed.orientation {
        DashOrientation::Horizontal => {
            let period = cell.width / count_f64;
            let dash_length = period * DASH_DUTY_CYCLE;
            let leading_margin = period * DASH_LEADING_MARGIN_FRACTION;
            for index in 0..count {
                let start_x = period.mul_add(usize_to_f64(index), cell.x0 + leading_margin);
                append_rect(commands, start_x, cell.cy - half, dash_length, thickness);
            }
        }
        DashOrientation::Vertical => {
            let period = cell.height / count_f64;
            let dash_length = period * DASH_DUTY_CYCLE;
            let leading_margin = period * DASH_LEADING_MARGIN_FRACTION;
            for index in 0..count {
                let start_y = period.mul_add(usize_to_f64(index), cell.y0 + leading_margin);
                append_rect(commands, cell.cx - half, start_y, thickness, dash_length);
            }
        }
    }
}

fn emit_rounded_corner(commands: &mut String, corner: RoundedCorner, cell: CellRect) {
    let radius = (cell.width * 0.5).min(cell.height * 0.5);
    if radius <= 0.0 {
        return;
    }

    if !commands.is_empty() {
        commands.push(' ');
    }

    let r_str = fmt_num(radius);
    let cx = fmt_num(cell.cx);
    let cy = fmt_num(cell.cy);

    match corner {
        RoundedCorner::DownRight => {
            let _ = write!(
                commands,
                "M{cx} {}L{cx} {}A{r_str} {r_str} 0 0 1 {} {cy}L{} {cy}",
                fmt_num(cell.y1),
                fmt_num(cell.cy + radius),
                fmt_num(cell.cx + radius),
                fmt_num(cell.x1),
            );
        }
        RoundedCorner::DownLeft => {
            let _ = write!(
                commands,
                "M{cx} {}L{cx} {}A{r_str} {r_str} 0 0 0 {} {cy}L{} {cy}",
                fmt_num(cell.y1),
                fmt_num(cell.cy + radius),
                fmt_num(cell.cx - radius),
                fmt_num(cell.x0),
            );
        }
        RoundedCorner::UpLeft => {
            let _ = write!(
                commands,
                "M{cx} {}L{cx} {}A{r_str} {r_str} 0 0 1 {} {cy}L{} {cy}",
                fmt_num(cell.y0),
                fmt_num(cell.cy - radius),
                fmt_num(cell.cx - radius),
                fmt_num(cell.x0),
            );
        }
        RoundedCorner::UpRight => {
            let _ = write!(
                commands,
                "M{cx} {}L{cx} {}A{r_str} {r_str} 0 0 0 {} {cy}L{} {cy}",
                fmt_num(cell.y0),
                fmt_num(cell.cy - radius),
                fmt_num(cell.cx + radius),
                fmt_num(cell.x1),
            );
        }
    }
}

fn emit_diagonal(
    commands: &mut String,
    diagonal: DiagonalKind,
    cell: CellRect,
    light_stroke_pixels: f64,
) {
    let diag_len = cell.width.hypot(cell.height);
    let half_stroke = light_stroke_pixels * 0.5;
    let dx = (half_stroke * diag_len / cell.height).min(cell.width);
    let dy = (half_stroke * diag_len / cell.width).min(cell.height);

    match diagonal {
        DiagonalKind::UpperRightToLowerLeft => {
            emit_rising_diagonal(commands, cell, dx, dy);
        }
        DiagonalKind::UpperLeftToLowerRight => {
            emit_falling_diagonal(commands, cell, dx, dy);
        }
        DiagonalKind::Cross => {
            emit_rising_diagonal(commands, cell, dx, dy);
            emit_falling_diagonal(commands, cell, dx, dy);
        }
    }
}

fn emit_rising_diagonal(commands: &mut String, cell: CellRect, dx: f64, dy: f64) {
    if !commands.is_empty() {
        commands.push(' ');
    }

    let _ = write!(
        commands,
        "M{} {}L{} {}L{} {}L{} {}L{} {}L{} {}Z",
        fmt_num(cell.x1 - dx),
        fmt_num(cell.y0),
        fmt_num(cell.x1),
        fmt_num(cell.y0),
        fmt_num(cell.x1),
        fmt_num(cell.y0 + dy),
        fmt_num(cell.x0 + dx),
        fmt_num(cell.y1),
        fmt_num(cell.x0),
        fmt_num(cell.y1),
        fmt_num(cell.x0),
        fmt_num(cell.y1 - dy),
    );
}

fn emit_falling_diagonal(commands: &mut String, cell: CellRect, dx: f64, dy: f64) {
    if !commands.is_empty() {
        commands.push(' ');
    }

    let _ = write!(
        commands,
        "M{} {}L{} {}L{} {}L{} {}L{} {}L{} {}Z",
        fmt_num(cell.x0),
        fmt_num(cell.y0),
        fmt_num(cell.x0 + dx),
        fmt_num(cell.y0),
        fmt_num(cell.x1),
        fmt_num(cell.y1 - dy),
        fmt_num(cell.x1),
        fmt_num(cell.y1),
        fmt_num(cell.x1 - dx),
        fmt_num(cell.y1),
        fmt_num(cell.x0),
        fmt_num(cell.y0 + dy),
    );
}

fn emit_block_element(commands: &mut String, block: BlockElement, cell: CellRect) {
    match block {
        BlockElement::Full
        | BlockElement::ShadeLight
        | BlockElement::ShadeMedium
        | BlockElement::ShadeDark => {
            append_rect_bounds(commands, cell.x0, cell.y0, cell.x1, cell.y1);
        }
        BlockElement::UpperHalf => {
            append_rect_bounds(commands, cell.x0, cell.y0, cell.x1, cell.cy);
        }
        BlockElement::LowerEighths(eighths) => {
            let top = cell.height.mul_add(f64::from(8 - eighths) / 8.0, cell.y0);
            append_rect_bounds(commands, cell.x0, top, cell.x1, cell.y1);
        }
        BlockElement::LeftEighths(eighths) => {
            let width = cell.width * (f64::from(eighths) / 8.0);
            append_rect(commands, cell.x0, cell.y0, width, cell.height);
        }
        BlockElement::RightHalf => {
            append_rect_bounds(commands, cell.cx, cell.y0, cell.x1, cell.y1);
        }
        BlockElement::UpperOneEighth => {
            let height = cell.height / 8.0;
            append_rect(commands, cell.x0, cell.y0, cell.width, height);
        }
        BlockElement::RightOneEighth => {
            let left = cell.x1 - (cell.width / 8.0);
            append_rect_bounds(commands, left, cell.y0, cell.x1, cell.y1);
        }
        BlockElement::Quadrants(mask) => {
            if mask & QUADRANT_UPPER_LEFT != 0 {
                append_rect_bounds(commands, cell.x0, cell.y0, cell.cx, cell.cy);
            }
            if mask & QUADRANT_UPPER_RIGHT != 0 {
                append_rect_bounds(commands, cell.cx, cell.y0, cell.x1, cell.cy);
            }
            if mask & QUADRANT_LOWER_LEFT != 0 {
                append_rect_bounds(commands, cell.x0, cell.cy, cell.cx, cell.y1);
            }
            if mask & QUADRANT_LOWER_RIGHT != 0 {
                append_rect_bounds(commands, cell.cx, cell.cy, cell.x1, cell.y1);
            }
        }
    }
}

const fn usize_to_f64(value: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "dash indices are tiny (0..4) and exact in f64"
    )]
    {
        value as f64
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use crate::render::color::ResolvedCellColors;
    use crate::render::types::CellMetrics;
    use crate::theme::RgbColor;

    use super::{BoxDrawingBatch, box_or_block_char};

    fn sample_metrics() -> CellMetrics {
        CellMetrics::from_font_size_pixels(NonZeroU16::new(14).expect("14 is non-zero"))
    }

    fn opaque_white() -> ResolvedCellColors {
        ResolvedCellColors {
            foreground: RgbColor::new(0xee, 0xee, 0xee),
            background: None,
            foreground_opacity: 1.0,
            draw_text: true,
        }
    }

    #[test]
    fn recognizes_only_single_codepoints_in_box_and_block_range() {
        for codepoint in 0x2500_u32..=0x259F {
            let ch = char::from_u32(codepoint).expect("valid Unicode scalar");
            let mut buf = [0_u8; 4];
            let text = ch.encode_utf8(&mut buf);
            assert_eq!(box_or_block_char(text), Some(ch));
        }

        assert_eq!(box_or_block_char("a"), None);
        assert_eq!(box_or_block_char(" "), None);
        assert_eq!(box_or_block_char("\u{24FF}"), None);
        assert_eq!(box_or_block_char("\u{25A0}"), None);
        assert_eq!(box_or_block_char("──"), None);
    }

    #[test]
    fn emits_non_empty_svg_path_for_every_codepoint_in_range() {
        let metrics = sample_metrics();
        let colors = opaque_white();

        for codepoint in 0x2500_u32..=0x259F {
            let ch = char::from_u32(codepoint).expect("valid Unicode scalar");
            let mut batch = BoxDrawingBatch::new();
            batch.push_cell(
                ch,
                0.0,
                0.0,
                metrics.cell_width_pixels,
                metrics.cell_height_pixels,
                metrics,
                colors,
            );

            let mut xml = String::new();
            batch.emit_svg(&mut xml, metrics);
            assert!(
                xml.contains("<path d=\"M"),
                "U+{codepoint:04X} ({ch}) emitted unexpected SVG: {xml}"
            );
        }
    }

    #[test]
    fn batches_dim_box_and_diagonal_segments_into_single_fill_path() {
        let metrics = sample_metrics();
        let dim_colors = ResolvedCellColors {
            foreground: RgbColor::new(0xdd, 0xdd, 0xdd),
            background: None,
            foreground_opacity: 0.6,
            draw_text: true,
        };

        let mut batch = BoxDrawingBatch::new();
        for (col, ch) in ['┌', '─', '┐', '╳'].into_iter().enumerate() {
            let col_f64 = f64::from(u16::try_from(col).expect("small col"));
            batch.push_cell(
                ch,
                col_f64 * metrics.cell_width_pixels,
                0.0,
                metrics.cell_width_pixels,
                metrics.cell_height_pixels,
                metrics,
                dim_colors,
            );
        }

        let mut xml = String::new();
        batch.emit_svg(&mut xml, metrics);

        assert_eq!(
            xml.matches("<path ").count(),
            1,
            "expected all dim orthogonal and diagonal segments batched into one path:\n{xml}"
        );
        assert!(xml.contains("fill-opacity=\"0.6\""));
    }

    #[test]
    fn skips_hidden_cells_and_scales_shade_opacity() {
        let metrics = sample_metrics();
        let hidden = ResolvedCellColors {
            draw_text: false,
            ..opaque_white()
        };
        let dim_shade = ResolvedCellColors {
            foreground_opacity: 0.6,
            ..opaque_white()
        };

        let mut batch = BoxDrawingBatch::new();
        batch.push_cell('█', 0.0, 0.0, 8.4, 19.6, metrics, hidden);
        batch.push_cell('░', 8.4, 0.0, 8.4, 19.6, metrics, dim_shade);
        batch.push_cell('▒', 16.8, 0.0, 8.4, 19.6, metrics, opaque_white());
        batch.push_cell('▓', 25.2, 0.0, 8.4, 19.6, metrics, opaque_white());

        let mut xml = String::new();
        batch.emit_svg(&mut xml, metrics);

        assert_eq!(xml.matches("<path ").count(), 3);
        assert!(xml.contains("fill-opacity=\"0.15\""));
        assert!(xml.contains("fill-opacity=\"0.5\""));
        assert!(xml.contains("fill-opacity=\"0.75\""));
        assert!(xml.contains("shape-rendering=\"crispEdges\""));
    }

    #[test]
    fn emits_rounded_corners_and_double_junctions_cleanly() {
        let metrics = sample_metrics();
        let colors = opaque_white();
        let mut batch = BoxDrawingBatch::new();

        for (col, ch) in ['╭', '╮', '╯', '╰', '╔', '╠', '╬', '╟', '╞', '╥', '╫']
            .into_iter()
            .enumerate()
        {
            let col_f64 = f64::from(u16::try_from(col).expect("small col"));
            batch.push_cell(
                ch,
                col_f64 * metrics.cell_width_pixels,
                0.0,
                metrics.cell_width_pixels,
                metrics.cell_height_pixels,
                metrics,
                colors,
            );
        }

        let mut xml = String::new();
        batch.emit_svg(&mut xml, metrics);

        assert!(xml.contains("fill=\"none\" stroke=\"#eeeeee\" stroke-width=\"1.19\""));
        assert!(xml.contains("A4.2 4.2 0 0 1"));
        assert!(xml.contains("A4.2 4.2 0 0 0"));
    }
}
