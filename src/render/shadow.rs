use resvg::tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LinearGradient, Mask, Paint,
    PathBuilder, Pixmap, PixmapPaint, Point, PremultipliedColorU8, Rect, SpreadMode, Transform,
};

use crate::background::ResolvedBackdrop;

use super::types::RasterShadowPlan;

const KAPPA: f32 = 0.552_284_8;

/// Paints the resolved canvas backdrop directly onto `pixmap`, avoiding `resvg` filter-layer overhead.
pub fn paint_backdrop(
    pixmap: &mut Pixmap,
    backdrop: &ResolvedBackdrop,
    logical_width_pixels: f64,
    logical_height_pixels: f64,
    scale: f32,
) {
    let Some(rect) = Rect::from_xywh(
        0.0,
        0.0,
        f64_to_f32(logical_width_pixels) * scale,
        f64_to_f32(logical_height_pixels) * scale,
    ) else {
        return;
    };

    match backdrop {
        ResolvedBackdrop::Transparent => {}
        ResolvedBackdrop::Solid(color) => {
            let mut paint = Paint {
                blend_mode: BlendMode::SourceOver,
                anti_alias: true,
                ..Paint::default()
            };
            paint.set_color_rgba8(color.red, color.green, color.blue, color.alpha);
            pixmap.fill_rect(rect, &paint, Transform::identity(), None);
        }
        ResolvedBackdrop::LinearGradient(gradient) => {
            let start = Point::from_xy(
                f64_to_f32(gradient.x1_pixels) * scale,
                f64_to_f32(gradient.y1_pixels) * scale,
            );
            let end = Point::from_xy(
                f64_to_f32(gradient.x2_pixels) * scale,
                f64_to_f32(gradient.y2_pixels) * scale,
            );

            let stops: Vec<GradientStop> = gradient
                .stops
                .iter()
                .map(|stop| {
                    GradientStop::new(
                        f64_to_f32(stop.offset),
                        Color::from_rgba8(
                            stop.color.red,
                            stop.color.green,
                            stop.color.blue,
                            stop.color.alpha,
                        ),
                    )
                })
                .collect();

            if let Some(shader) =
                LinearGradient::new(start, end, stops, SpreadMode::Pad, Transform::identity())
            {
                let paint = Paint {
                    shader,
                    blend_mode: BlendMode::SourceOver,
                    anti_alias: true,
                    ..Paint::default()
                };
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            } else if let Some(last) = gradient.stops.last() {
                let mut paint = Paint {
                    blend_mode: BlendMode::SourceOver,
                    anti_alias: true,
                    ..Paint::default()
                };
                paint.set_color_rgba8(
                    last.color.red,
                    last.color.green,
                    last.color.blue,
                    last.color.alpha,
                );
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }
    }
}

/// Paints a rounded-rectangle drop shadow directly onto `pixmap` using a downsampled 1-channel
/// 3-pass separable box blur, matching SVG `<feDropShadow>` at a fraction of the memory and CPU.
pub fn paint_drop_shadow(pixmap: &mut Pixmap, plan: &RasterShadowPlan, scale: f32) {
    let opacity = f64_to_f32(plan.shadow.opacity.clamp(0.0, 1.0));
    if opacity <= 0.0 || plan.frame_width_pixels <= 0.0 || plan.frame_height_pixels <= 0.0 {
        return;
    }

    let canvas_width = pixmap.width();
    let canvas_height = pixmap.height();
    let sigma_pixels = f64_to_f32(plan.shadow.blur_radius_pixels * 0.5).max(0.0) * scale;
    let downsample: u32 = if sigma_pixels >= 12.0 {
        4
    } else if sigma_pixels >= 4.0 {
        2
    } else {
        1
    };

    let small_width = canvas_width.div_ceil(downsample).max(1);
    let small_height = canvas_height.div_ceil(downsample).max(1);

    let ratio_x = u32_to_f32(small_width) / u32_to_f32(canvas_width);
    let ratio_y = u32_to_f32(small_height) / u32_to_f32(canvas_height);
    let scale_x = ratio_x * scale;
    let scale_y = ratio_y * scale;
    let sigma_downsampled = sigma_pixels * ratio_x.min(ratio_y);

    let rect_x = f64_to_f32(plan.window_origin_x_pixels + plan.shadow.offset_x_pixels) * scale_x;
    let rect_y = f64_to_f32(plan.window_origin_y_pixels + plan.shadow.offset_y_pixels) * scale_y;
    let rect_w = f64_to_f32(plan.frame_width_pixels) * scale_x;
    let rect_h = f64_to_f32(plan.frame_height_pixels) * scale_y;
    let radius_x = (f64_to_f32(plan.corner_radius_pixels) * scale_x)
        .max(0.0)
        .min(rect_w * 0.5);
    let radius_y = (f64_to_f32(plan.corner_radius_pixels) * scale_y)
        .max(0.0)
        .min(rect_h * 0.5);

    let Some(path) = build_rounded_rect_path(rect_x, rect_y, rect_w, rect_h, radius_x, radius_y)
    else {
        return;
    };

    let Some(mut mask) = Mask::new(small_width, small_height) else {
        return;
    };
    mask.fill_path(&path, FillRule::Winding, true, Transform::identity());

    let mut alpha: Vec<f32> = mask
        .data()
        .iter()
        .map(|&coverage| f32::from(coverage) / 255.0)
        .collect();

    if sigma_downsampled > 0.0 {
        box_blur_alpha_3pass(
            &mut alpha,
            usize::try_from(small_width).unwrap_or(1),
            usize::try_from(small_height).unwrap_or(1),
            sigma_downsampled,
        );
    }

    let Some(mut shadow_pixmap) = Pixmap::new(small_width, small_height) else {
        return;
    };

    let color = plan.shadow.color;
    for (pixel_slot, &blurred_alpha) in shadow_pixmap.pixels_mut().iter_mut().zip(alpha.iter()) {
        let effective_alpha = (blurred_alpha * opacity).clamp(0.0, 1.0);
        let alpha_u8 = float_unit_to_u8(effective_alpha);
        if alpha_u8 == 0 {
            continue;
        }

        let red = premultiply_channel(color.red, alpha_u8);
        let green = premultiply_channel(color.green, alpha_u8);
        let blue = premultiply_channel(color.blue, alpha_u8);
        *pixel_slot = PremultipliedColorU8::from_rgba(red, green, blue, alpha_u8)
            .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }

    let upsample_x = u32_to_f32(canvas_width) / u32_to_f32(small_width);
    let upsample_y = u32_to_f32(canvas_height) / u32_to_f32(small_height);
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    pixmap.draw_pixmap(
        0,
        0,
        shadow_pixmap.as_ref(),
        &paint,
        Transform::from_scale(upsample_x, upsample_y),
        None,
    );
}

fn build_rounded_rect_path(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    rx: f32,
    ry: f32,
) -> Option<resvg::tiny_skia::Path> {
    let mut builder = PathBuilder::new();
    let right = x + width;
    let bottom = y + height;

    if rx <= 0.0 || ry <= 0.0 {
        builder.push_rect(Rect::from_xywh(x, y, width, height)?);
        return builder.finish();
    }

    let kx = rx * KAPPA;
    let ky = ry * KAPPA;

    builder.move_to(x + rx, y);
    builder.line_to(right - rx, y);
    builder.cubic_to(right - rx + kx, y, right, y + ry - ky, right, y + ry);
    builder.line_to(right, bottom - ry);
    builder.cubic_to(
        right,
        bottom - ry + ky,
        right - rx + kx,
        bottom,
        right - rx,
        bottom,
    );
    builder.line_to(x + rx, bottom);
    builder.cubic_to(x + rx - kx, bottom, x, bottom - ry + ky, x, bottom - ry);
    builder.line_to(x, y + ry);
    builder.cubic_to(x, y + ry - ky, x + rx - kx, y, x + rx, y);
    builder.close();

    builder.finish()
}

/// Applies 3 separable box-blur passes approximating a Gaussian blur of standard deviation `sigma`
/// using Kovesi's variance-matched odd kernel widths and zero-padded boundaries.
pub fn box_blur_alpha_3pass(buffer: &mut [f32], width: usize, height: usize, sigma: f32) {
    if width == 0 || height == 0 || sigma <= 0.0 {
        return;
    }

    let radii = box_radii_for_sigma(sigma);
    let mut scratch = vec![0.0_f32; buffer.len()];
    let mut col_sums = vec![0.0_f32; width];

    for radius in radii {
        if radius == 0 {
            continue;
        }

        box_blur_horizontal(buffer, &mut scratch, width, height, radius);
        box_blur_vertical(&scratch, buffer, &mut col_sums, width, height, radius);
    }
}

fn box_radii_for_sigma(sigma: f32) -> [usize; 3] {
    let ideal_width = (4.0 * sigma).mul_add(sigma, 1.0).sqrt();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "ideal_width is >= 1.0 and bounded by practical pixel radii"
    )]
    let mut lower_width = ideal_width.floor() as usize;
    if lower_width.is_multiple_of(2) {
        lower_width = lower_width.saturating_sub(1);
    }
    lower_width = lower_width.max(1);

    let upper_width = lower_width + 2;
    let lower_f = usize_to_f32(lower_width);
    let numerator = 3.0_f32.mul_add(
        -(lower_f * lower_f),
        12.0_f32.mul_add(sigma * sigma, -12.0 * lower_f) - 9.0,
    );
    let denominator = (-4.0_f32).mul_add(lower_f, -4.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "m is explicitly clamped to 0.0..=3.0 before casting to usize"
    )]
    let lower_pass_count = (numerator / denominator).round().clamp(0.0, 3.0) as usize;

    let lower_radius = (lower_width - 1) / 2;
    let upper_radius = (upper_width - 1) / 2;

    [
        if 0 < lower_pass_count {
            lower_radius
        } else {
            upper_radius
        },
        if 1 < lower_pass_count {
            lower_radius
        } else {
            upper_radius
        },
        if 2 < lower_pass_count {
            lower_radius
        } else {
            upper_radius
        },
    ]
}

fn box_blur_horizontal(
    source: &[f32],
    destination: &mut [f32],
    width: usize,
    height: usize,
    radius: usize,
) {
    let inv_divisor = 1.0 / usize_to_f32(2 * radius + 1);

    for row_index in 0..height {
        let row_start = row_index * width;
        let src_row = &source[row_start..row_start + width];
        let dst_row = &mut destination[row_start..row_start + width];

        let mut running_sum = 0.0_f32;
        let initial_end = radius.min(width - 1);
        for &value in &src_row[..=initial_end] {
            running_sum += value;
        }

        for (x, dst_slot) in dst_row.iter_mut().enumerate().take(width) {
            *dst_slot = running_sum * inv_divisor;

            let add_index = x + radius + 1;
            if add_index < width {
                running_sum += src_row[add_index];
            }

            if let Some(sub_index) = x.checked_sub(radius) {
                running_sum -= src_row[sub_index];
            }
        }
    }
}

fn box_blur_vertical(
    source: &[f32],
    destination: &mut [f32],
    column_sums: &mut [f32],
    width: usize,
    height: usize,
    radius: usize,
) {
    let inv_divisor = 1.0 / usize_to_f32(2 * radius + 1);
    column_sums.fill(0.0);

    let initial_end = radius.min(height - 1);
    for row_index in 0..=initial_end {
        let row = &source[row_index * width..(row_index + 1) * width];
        for (sum_slot, &value) in column_sums.iter_mut().zip(row.iter()) {
            *sum_slot += value;
        }
    }

    for y in 0..height {
        let dst_row = &mut destination[y * width..(y + 1) * width];
        for (dst_slot, &sum_value) in dst_row.iter_mut().zip(column_sums.iter()) {
            *dst_slot = sum_value * inv_divisor;
        }

        let add_row_index = y + radius + 1;
        if add_row_index < height {
            let add_row = &source[add_row_index * width..(add_row_index + 1) * width];
            for (sum_slot, &value) in column_sums.iter_mut().zip(add_row.iter()) {
                *sum_slot += value;
            }
        }

        if let Some(sub_row_index) = y.checked_sub(radius) {
            let sub_row = &source[sub_row_index * width..(sub_row_index + 1) * width];
            for (sum_slot, &value) in column_sums.iter_mut().zip(sub_row.iter()) {
                *sum_slot -= value;
            }
        }
    }
}

fn premultiply_channel(channel: u8, alpha: u8) -> u8 {
    let product = (u16::from(channel) * u16::from(alpha) + 127) / 255;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "product is at most (255 * alpha + 127) / 255 <= alpha <= 255"
    )]
    {
        (product as u8).min(alpha)
    }
}

fn float_unit_to_u8(value: f32) -> u8 {
    let scaled = (value.clamp(0.0, 1.0) * 255.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled is clamped to 0.0..=255.0"
    )]
    {
        scaled as u8
    }
}

const fn f64_to_f32(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "pixel coordinates and opacities are rasterized in f32 by tiny-skia"
    )]
    {
        value as f32
    }
}

const fn u32_to_f32(value: u32) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "pixmap dimensions are bounded well below 2^24"
    )]
    {
        value as f32
    }
}

const fn usize_to_f32(value: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "kernel widths and buffer lengths are well below 2^24"
    )]
    {
        value as f32
    }
}

#[cfg(test)]
mod tests {
    use resvg::tiny_skia::{Pixmap, Transform};
    use resvg::usvg::{Options, Tree};

    use crate::background::{BackgroundSpec, RgbaColor, resolve_canvas_style};
    use crate::cli::{WindowMode, WindowTheme};
    use crate::render::{CellMetrics, SvgFontStack, build_svg, load_font_database};
    use crate::terminal::{CellStyle, PositionedCell, TerminalDocument, TerminalRow};
    use crate::theme::load_theme;
    use crate::window::resolve_window_chrome;

    use super::{box_blur_alpha_3pass, paint_backdrop, paint_drop_shadow};

    #[test]
    fn three_pass_box_blur_is_symmetric_and_conserves_interior_mass() {
        let size = 31;
        let center = size / 2;
        let mut buffer = vec![0.0_f32; size * size];
        buffer[center * size + center] = 1.0;

        box_blur_alpha_3pass(&mut buffer, size, size, 2.5);

        let total_mass: f32 = buffer.iter().sum();
        assert!(
            (total_mass - 1.0).abs() < 1e-4,
            "expected conserved mass ~1.0, got {total_mass}"
        );

        let peak = buffer[center * size + center];
        assert!(peak > 0.0 && peak < 1.0);
        for offset in 1..=6 {
            let left = buffer[center * size + (center - offset)];
            let right = buffer[center * size + (center + offset)];
            let top = buffer[(center - offset) * size + center];
            let bottom = buffer[(center + offset) * size + center];
            assert!((left - right).abs() < 1e-6);
            assert!((top - bottom).abs() < 1e-6);
            assert!((left - top).abs() < 1e-6);
        }
    }

    fn is_on_rounded_window_rim(
        x_px: f64,
        y_px: f64,
        plan: &crate::render::types::RasterShadowPlan,
        scale: f32,
    ) -> bool {
        let scale_f = f64::from(scale);
        let half_w = plan.frame_width_pixels * scale_f * 0.5;
        let half_h = plan.frame_height_pixels * scale_f * 0.5;
        let center_x = plan.window_origin_x_pixels.mul_add(scale_f, half_w);
        let center_y = plan.window_origin_y_pixels.mul_add(scale_f, half_h);
        let radius = (plan.corner_radius_pixels * scale_f)
            .min(half_w)
            .min(half_h);

        let qx = (x_px + 0.5 - center_x).abs() - (half_w - radius);
        let qy = (y_px + 0.5 - center_y).abs() - (half_h - radius);
        let signed_dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;

        signed_dist.abs() <= 2.5
    }

    fn assert_pixmap_matches_resvg_shadow(
        reference: &Pixmap,
        fast: &Pixmap,
        plan: &crate::render::types::RasterShadowPlan,
        scale: f32,
        label: &BackgroundSpec,
    ) {
        let width = usize::try_from(reference.width()).unwrap_or(1);

        let mut max_halo_diff = 0_u8;
        let mut max_halo_pos = (0_usize, 0_usize);
        let mut max_halo_pair = ([0_u8; 4], [0_u8; 4]);
        let mut max_overall_diff = 0_u8;
        for (idx, (ref_px, fast_px)) in reference
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(fast.data().as_chunks::<4>().0.iter())
            .enumerate()
        {
            let px_diff = ref_px
                .iter()
                .zip(fast_px.iter())
                .map(|(&a, &b)| a.abs_diff(b))
                .max()
                .unwrap_or(0);
            max_overall_diff = max_overall_diff.max(px_diff);

            let x = idx % width;
            let y = idx / width;
            if !is_on_rounded_window_rim(usize_to_f64(x), usize_to_f64(y), plan, scale)
                && px_diff > max_halo_diff
            {
                max_halo_diff = px_diff;
                max_halo_pos = (x, y);
                max_halo_pair = (
                    [ref_px[0], ref_px[1], ref_px[2], ref_px[3]],
                    [fast_px[0], fast_px[1], fast_px[2], fast_px[3]],
                );
            }
        }

        // Shadow halo & interior match resvg closely (allowing small 3-box vs 5-box + downsampling
        // differences); the ~2px window outer AA rim differs slightly because SVG <feDropShadow>
        // composites an extra #000000 SourceGraphic beneath the window clip.
        assert!(
            max_halo_diff <= 14,
            "expected close halo/interior match for {label:?}, max_halo_diff={max_halo_diff} at {max_halo_pos:?} ref={:?} fast={:?}, max_overall_diff={max_overall_diff}",
            max_halo_pair.0,
            max_halo_pair.1,
        );
        assert!(
            max_overall_diff <= 48,
            "expected bounded rim diff for {label:?}, max_overall_diff={max_overall_diff}"
        );
    }

    const fn usize_to_f64(value: usize) -> f64 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "test pixel coordinates are small integers"
        )]
        {
            value as f64
        }
    }

    #[test]
    fn native_backdrop_and_shadow_closely_match_resvg_across_backdrops() {
        let fonts = load_font_database("JetBrains Mono").expect("bundled fonts load");
        let theme = load_theme("default-dark").expect("bundled dark theme loads");
        let chrome = resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &theme.palette)
            .expect("chrome resolves");
        let metrics = CellMetrics::from_font_size_pixels(
            std::num::NonZeroU16::new(14).expect("14 is non-zero"),
        );

        let doc = TerminalDocument {
            columns: 12,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![PositionedCell {
                    column: 0,
                    width_columns: 1,
                    text: String::from("X"),
                    style: CellStyle::default(),
                }],
            }],
            truncated_row_count: 0,
            title: Some(String::from("shadow")),
        };

        let backdrops = [
            BackgroundSpec::Transparent,
            BackgroundSpec::Solid(RgbaColor::new(0x1e, 0x22, 0x2a, 0xff)),
            "linear-gradient(135deg, #667eea, #764ba2)"
                .parse()
                .expect("gradient parses"),
        ];

        for backdrop in backdrops {
            let canvas = resolve_canvas_style(&backdrop, 24, true, &chrome);
            let svg = build_svg(
                &doc,
                &theme.palette,
                &chrome,
                &canvas,
                metrics,
                &SvgFontStack::new("JetBrains Mono"),
            );
            let plan = svg
                .raster_shadow_plan
                .as_ref()
                .expect("shadow plan present");

            let options = Options {
                font_family: String::from("JetBrains Mono"),
                fontdb: fonts.database.clone(),
                ..Options::default()
            };
            let full_tree = Tree::from_str(&svg.xml, &options).expect("full SVG parses");
            let window_xml = super::super::svg::build_window_only_svg(&svg, plan);
            let window_tree = Tree::from_str(&window_xml, &options).expect("window SVG parses");

            let scale = 2.0_f32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "test SVG dimensions are small positive integers"
            )]
            let width = (full_tree.size().width() * scale).ceil() as u32;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "test SVG dimensions are small positive integers"
            )]
            let height = (full_tree.size().height() * scale).ceil() as u32;

            let mut reference_pixmap = Pixmap::new(width, height).expect("ref pixmap");
            resvg::render(
                &full_tree,
                Transform::from_scale(scale, scale),
                &mut reference_pixmap.as_mut(),
            );

            let mut fast_pixmap = Pixmap::new(width, height).expect("fast pixmap");
            paint_backdrop(
                &mut fast_pixmap,
                &plan.backdrop,
                svg.width_pixels,
                svg.height_pixels,
                scale,
            );
            paint_drop_shadow(&mut fast_pixmap, plan, scale);
            resvg::render(
                &window_tree,
                Transform::from_scale(scale, scale),
                &mut fast_pixmap.as_mut(),
            );

            assert_pixmap_matches_resvg_shadow(
                &reference_pixmap,
                &fast_pixmap,
                plan,
                scale,
                &backdrop,
            );
        }
    }
}
