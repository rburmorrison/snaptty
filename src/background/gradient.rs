use std::f64::consts::FRAC_1_SQRT_2;

use super::types::{
    GradientDirection, GradientStop, LinearGradientSpec, ResolvedGradientStop,
    ResolvedLinearGradient, StopOffsetPercent,
};

/// Projects a CSS [`LinearGradientSpec`] onto a canvas of `(width_pixels, height_pixels)` using
/// CSS Images Level 3 gradient line geometry.
#[must_use]
pub fn resolve_linear_gradient(
    spec: &LinearGradientSpec,
    width_pixels: f64,
    height_pixels: f64,
) -> ResolvedLinearGradient {
    let (unit_x, unit_y) = direction_unit_vector(spec.direction, width_pixels, height_pixels);

    let line_length = width_pixels.mul_add(unit_x.abs(), height_pixels * unit_y.abs());
    let half_length = line_length * 0.5;
    let center_x = width_pixels * 0.5;
    let center_y = height_pixels * 0.5;

    let x1_pixels = canonicalize_zero((-half_length).mul_add(unit_x, center_x));
    let y1_pixels = canonicalize_zero((-half_length).mul_add(unit_y, center_y));
    let x2_pixels = canonicalize_zero(half_length.mul_add(unit_x, center_x));
    let y2_pixels = canonicalize_zero(half_length.mul_add(unit_y, center_y));

    let stops = resolve_gradient_stops(&spec.stops);

    ResolvedLinearGradient {
        x1_pixels,
        y1_pixels,
        x2_pixels,
        y2_pixels,
        stops,
    }
}

/// Normalizes CSS gradient stops to monotonically non-decreasing offsets in `0.0..=1.0`,
/// filling omitted positions via CSS Images Level 3 linear interpolation.
#[must_use]
pub fn resolve_gradient_stops(stops: &[GradientStop]) -> Vec<ResolvedGradientStop> {
    if stops.is_empty() {
        return Vec::new();
    }

    let mut offsets: Vec<Option<f64>> = stops
        .iter()
        .map(|stop| stop.position.map(StopOffsetPercent::fraction))
        .collect();

    if offsets[0].is_none() {
        offsets[0] = Some(0.0);
    }

    let last_index = offsets.len() - 1;
    if offsets[last_index].is_none() {
        offsets[last_index] = Some(1.0);
    }

    let mut max_seen = 0.0_f64;
    for value in offsets.iter_mut().flatten() {
        let clamped = value.max(max_seen);
        *value = clamped;
        max_seen = clamped;
    }

    let mut start_index = 0;
    while start_index < last_index {
        let Some(next_index) = offsets[start_index + 1..]
            .iter()
            .position(Option::is_some)
            .map(|relative| start_index + 1 + relative)
        else {
            break;
        };

        let gap_count = next_index - start_index;
        if gap_count > 1 {
            let start_offset = offsets[start_index].unwrap_or(0.0);
            let end_offset = offsets[next_index].unwrap_or(1.0);
            let step_span = index_to_f64(gap_count);

            for step in 1..gap_count {
                let progress = index_to_f64(step) / step_span;
                offsets[start_index + step] =
                    Some((end_offset - start_offset).mul_add(progress, start_offset));
            }
        }

        start_index = next_index;
    }

    stops
        .iter()
        .zip(offsets)
        .map(|(stop, offset)| ResolvedGradientStop {
            color: stop.color,
            offset: canonicalize_zero(offset.unwrap_or(1.0)),
        })
        .collect()
}

fn direction_unit_vector(
    direction: GradientDirection,
    width_pixels: f64,
    height_pixels: f64,
) -> (f64, f64) {
    match direction {
        GradientDirection::ToTop => (0.0, -1.0),
        GradientDirection::ToRight => (1.0, 0.0),
        GradientDirection::ToBottom => (0.0, 1.0),
        GradientDirection::ToLeft => (-1.0, 0.0),
        GradientDirection::Angle(angle) => {
            let radians = angle.radians();
            (
                canonicalize_zero(radians.sin()),
                canonicalize_zero(-radians.cos()),
            )
        }
        GradientDirection::ToTopRight => {
            magic_corner_vector(1.0, -1.0, width_pixels, height_pixels)
        }
        GradientDirection::ToBottomRight => {
            magic_corner_vector(1.0, 1.0, width_pixels, height_pixels)
        }
        GradientDirection::ToBottomLeft => {
            magic_corner_vector(-1.0, 1.0, width_pixels, height_pixels)
        }
        GradientDirection::ToTopLeft => {
            magic_corner_vector(-1.0, -1.0, width_pixels, height_pixels)
        }
    }
}

/// Computes the CSS Images 3 "magic corner" unit vector perpendicular to the opposite-corner
/// diagonal so the 50% midpoint runs directly through the other two corners on rectangular canvases.
fn magic_corner_vector(
    sign_x: f64,
    sign_y: f64,
    width_pixels: f64,
    height_pixels: f64,
) -> (f64, f64) {
    if width_pixels > 0.0 && height_pixels > 0.0 {
        let diagonal = width_pixels.hypot(height_pixels);
        (
            sign_x * (height_pixels / diagonal),
            sign_y * (width_pixels / diagonal),
        )
    } else {
        (sign_x * FRAC_1_SQRT_2, sign_y * FRAC_1_SQRT_2)
    }
}

fn canonicalize_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

const fn index_to_f64(index: usize) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "gradient stop indices are far below f64's 2^53 exact integer limit"
    )]
    {
        index as f64
    }
}
