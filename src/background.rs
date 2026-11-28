//! Outer canvas background parsing, gradient geometry, and canvas layout.

mod gradient;
mod parser;
mod types;

pub use gradient::{resolve_gradient_stops, resolve_linear_gradient};
pub use parser::{parse_background, parse_color_token};
pub use types::{
    BackgroundSpec, CanvasLayout, CanvasStyle, GradientAngle, GradientDirection, GradientStop,
    LinearGradientSpec, ResolvedBackdrop, ResolvedGradientStop, ResolvedLinearGradient, RgbaColor,
    StopOffsetPercent,
};

use crate::window::WindowChrome;

/// Resolves outer canvas styling from the parsed background, padding, shadow toggle, and window
/// chrome shadow specification.
#[must_use]
pub fn resolve_canvas_style(
    background: &BackgroundSpec,
    padding_pixels: u32,
    show_shadow: bool,
    window_chrome: &WindowChrome,
) -> CanvasStyle {
    let shadow = show_shadow.then_some(window_chrome.shadow);

    CanvasStyle {
        background: background.clone(),
        padding_pixels,
        shadow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{WindowMode, WindowTheme};
    use crate::theme::{find_bundled_theme, parse_kitty_theme};
    use crate::window::{WindowFrameLayout, resolve_window_chrome};

    fn assert_close(actual: f64, expected: f64, label: &str) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "{label}: expected {expected}, got {actual}"
        );
    }

    fn default_dark_chrome() -> WindowChrome {
        let bundled = find_bundled_theme("default-dark").expect("bundled theme exists");
        let palette = parse_kitty_theme(bundled.contents).expect("bundled theme parses");
        resolve_window_chrome(WindowTheme::Generic, WindowMode::Auto, &palette)
            .expect("generic chrome resolves")
    }

    #[test]
    fn parses_transparent_and_hex_colors_with_optional_alpha() {
        assert_eq!(
            parse_background("  TRANSPARENT ").expect("transparent"),
            BackgroundSpec::Transparent
        );

        assert_eq!(
            parse_background("#abc").expect("#rgb"),
            BackgroundSpec::Solid(RgbaColor::new(0xaa, 0xbb, 0xcc, 0xff))
        );
        assert_eq!(
            parse_background("#abcf").expect("#rgba"),
            BackgroundSpec::Solid(RgbaColor::new(0xaa, 0xbb, 0xcc, 0xff))
        );
        assert_eq!(
            parse_background("#a8c0").expect("#rgba transparent"),
            BackgroundSpec::Solid(RgbaColor::new(0xaa, 0x88, 0xcc, 0x00))
        );
        assert_eq!(
            parse_background("#1e1e2e").expect("#rrggbb"),
            BackgroundSpec::Solid(RgbaColor::new(0x1e, 0x1e, 0x2e, 0xff))
        );
        assert_eq!(
            parse_background("#1E1E2E80").expect("#rrggbbaa"),
            BackgroundSpec::Solid(RgbaColor::new(0x1e, 0x1e, 0x2e, 0x80))
        );

        let translucent = parse_color_token("#11223344").expect("translucent");
        assert!(!translucent.is_opaque());
        assert!(!translucent.is_fully_transparent());
        assert_close(translucent.opacity(), f64::from(0x44) / 255.0, "opacity");
        assert_eq!(translucent.to_rgb_hex(), "#112233");
        assert_eq!(translucent.to_rgba_hex(), "#11223344");
        assert_eq!(translucent.to_string(), "#11223344");

        let opaque = parse_color_token("#112233").expect("opaque");
        assert!(opaque.is_opaque());
        assert_eq!(opaque.to_string(), "#112233");

        assert!(
            parse_color_token("transparent")
                .expect("transparent token")
                .is_fully_transparent()
        );
    }

    #[test]
    fn parses_linear_gradient_directions_units_and_stops() {
        let omitted_dir =
            parse_background("linear-gradient(#000, #fff)").expect("omitted direction");
        let BackgroundSpec::LinearGradient(spec) = omitted_dir else {
            panic!("expected LinearGradient");
        };
        assert_eq!(spec.direction, GradientDirection::ToBottom);
        assert_eq!(spec.stops.len(), 2);

        // Angle equivalence across units and wrapping.
        let deg_90 = parse_background("linear-gradient(90deg, #000, #fff)").expect("90deg");
        let turn_quarter =
            parse_background("linear-gradient(0.25turn, #000, #fff)").expect("0.25turn");
        let grad_100 = parse_background("linear-gradient(100grad, #000, #fff)").expect("100grad");
        assert_eq!(deg_90, turn_quarter);
        assert_eq!(deg_90, grad_100);

        let neg_45 = parse_background("linear-gradient(-45deg, #000, #fff)").expect("-45deg");
        let pos_315 = parse_background("linear-gradient(315deg, #000, #fff)").expect("315deg");
        assert_eq!(neg_45, pos_315);

        let bare_zero = parse_background("linear-gradient(0, #000, #fff)").expect("bare 0");
        let deg_zero = parse_background("linear-gradient(360deg, #000, #fff)").expect("360deg");
        assert_eq!(bare_zero, deg_zero);

        // Radians check.
        let rad_pi =
            parse_background("LINEAR-GRADIENT(3.141592653589793rad, #000, #fff)").expect("pi rad");
        let BackgroundSpec::LinearGradient(rad_spec) = rad_pi else {
            panic!("expected LinearGradient");
        };
        let GradientDirection::Angle(angle) = rad_spec.direction else {
            panic!("expected angle");
        };
        assert_close(angle.degrees(), 180.0, "pi radians in degrees");

        // All 8 `to <side/corner>` keywords including reversed word order.
        for (keyword, expected) in [
            ("to top", GradientDirection::ToTop),
            ("to right", GradientDirection::ToRight),
            ("to bottom", GradientDirection::ToBottom),
            ("to left", GradientDirection::ToLeft),
            ("to top right", GradientDirection::ToTopRight),
            ("to right top", GradientDirection::ToTopRight),
            ("to bottom right", GradientDirection::ToBottomRight),
            ("to right bottom", GradientDirection::ToBottomRight),
            ("to bottom left", GradientDirection::ToBottomLeft),
            ("to left bottom", GradientDirection::ToBottomLeft),
            ("to top left", GradientDirection::ToTopLeft),
            ("to left top", GradientDirection::ToTopLeft),
        ] {
            let input = format!("linear-gradient({keyword}, #111, #222)");
            let BackgroundSpec::LinearGradient(parsed) =
                parse_background(&input).expect("valid keyword direction")
            else {
                panic!("expected LinearGradient");
            };
            assert_eq!(parsed.direction, expected, "{keyword}");
        }

        // Mixed transparent stops and explicit percentage positions.
        let stops_gradient = parse_background(
            "linear-gradient(135deg, transparent 0%, #667eea80 45.5%, #764ba2 100%)",
        )
        .expect("multistop gradient");
        let BackgroundSpec::LinearGradient(parsed) = stops_gradient else {
            panic!("expected LinearGradient");
        };
        assert_eq!(parsed.stops.len(), 3);
        assert_eq!(parsed.stops[0].color, RgbaColor::TRANSPARENT);
        assert_eq!(
            parsed.stops[0].position,
            Some(StopOffsetPercent::new(0.0).expect("0%"))
        );
        assert_eq!(
            parsed.stops[1].position,
            Some(StopOffsetPercent::new(45.5).expect("45.5%"))
        );
        assert_eq!(
            parsed.stops[2].position,
            Some(StopOffsetPercent::new(100.0).expect("100%"))
        );
    }

    #[test]
    fn rejects_invalid_background_and_gradient_inputs() {
        for invalid in [
            "",
            "   ",
            "red",
            "#1",
            "#12",
            "#12345",
            "#1234567",
            "#123456789",
            "#zzzzzz",
            "linear-gradient()",
            "linear-gradient(   )",
            "linear-gradient(#000)",
            "linear-gradient(135deg, #000)",
            "linear-gradient(#000, )",
            "linear-gradient(, #000, #fff)",
            "linear-gradient(#000,, #fff)",
            "linear-gradient(to, #000, #fff)",
            "linear-gradient(to center, #000, #fff)",
            "linear-gradient(to top bottom, #000, #fff)",
            "linear-gradient(to left right, #000, #fff)",
            "linear-gradient(to top top, #000, #fff)",
            "linear-gradient(to top left right, #000, #fff)",
            "linear-gradient(45, #000, #fff)",
            "linear-gradient(45px, #000, #fff)",
            "linear-gradient(45 deg, #000, #fff)",
            "linear-gradient(#000 -10%, #fff)",
            "linear-gradient(#000 101%, #fff)",
            "linear-gradient(#000 50px, #fff)",
            "linear-gradient(#000 50 %, #fff)",
            "linear-gradient(#000 10% 20%, #fff)",
            "linear-gradient(rgb(0,0,0), #fff)",
        ] {
            assert!(
                parse_background(invalid).is_err(),
                "expected `{invalid}` to be rejected"
            );
        }
    }

    #[test]
    fn resolves_css_images_3_gradient_endpoints_for_square_and_rectangular_canvases() {
        // Cardinal directions on 200x100 canvas.
        let BackgroundSpec::LinearGradient(to_right) =
            parse_background("linear-gradient(to right, #000, #fff)").expect("to right")
        else {
            panic!("expected LinearGradient");
        };
        let resolved_right = resolve_linear_gradient(&to_right, 200.0, 100.0);
        assert_close(resolved_right.x1_pixels, 0.0, "to right x1");
        assert_close(resolved_right.y1_pixels, 50.0, "to right y1");
        assert_close(resolved_right.x2_pixels, 200.0, "to right x2");
        assert_close(resolved_right.y2_pixels, 50.0, "to right y2");

        let BackgroundSpec::LinearGradient(to_top) =
            parse_background("linear-gradient(0deg, #000, #fff)").expect("0deg")
        else {
            panic!("expected LinearGradient");
        };
        let resolved_top = resolve_linear_gradient(&to_top, 200.0, 100.0);
        assert_close(resolved_top.x1_pixels, 100.0, "0deg x1");
        assert_close(resolved_top.y1_pixels, 100.0, "0deg y1");
        assert_close(resolved_top.x2_pixels, 100.0, "0deg x2");
        assert_close(resolved_top.y2_pixels, 0.0, "0deg y2");

        // 135deg on square 100x100 hits corners (0, 0) -> (100, 100).
        let BackgroundSpec::LinearGradient(deg_135) =
            parse_background("linear-gradient(135deg, #000, #fff)").expect("135deg")
        else {
            panic!("expected LinearGradient");
        };
        let square_135 = resolve_linear_gradient(&deg_135, 100.0, 100.0);
        assert_close(square_135.x1_pixels, 0.0, "square 135deg x1");
        assert_close(square_135.y1_pixels, 0.0, "square 135deg y1");
        assert_close(square_135.x2_pixels, 100.0, "square 135deg x2");
        assert_close(square_135.y2_pixels, 100.0, "square 135deg y2");

        // `to bottom right` on rectangular 200x100: gradient line is perpendicular to (200, 0) -> (0, 100),
        // and its 50% line passes through both (200, 0) and (0, 100).
        let BackgroundSpec::LinearGradient(to_br) =
            parse_background("linear-gradient(to bottom right, #000, #fff)").expect("to br")
        else {
            panic!("expected LinearGradient");
        };
        let rect_br = resolve_linear_gradient(&to_br, 200.0, 100.0);
        let dx = rect_br.x2_pixels - rect_br.x1_pixels;
        let dy = rect_br.y2_pixels - rect_br.y1_pixels;
        let length_sq = dx.mul_add(dx, dy * dy);

        // Projection of top-right corner (200, 0) and bottom-left corner (0, 100) must equal 0.5.
        let top_right_projection =
            ((200.0 - rect_br.x1_pixels).mul_add(dx, (0.0 - rect_br.y1_pixels) * dy)) / length_sq;
        let bottom_left_projection =
            ((0.0 - rect_br.x1_pixels).mul_add(dx, (100.0 - rect_br.y1_pixels) * dy)) / length_sq;
        let top_left_projection =
            ((0.0 - rect_br.x1_pixels).mul_add(dx, (0.0 - rect_br.y1_pixels) * dy)) / length_sq;
        let bottom_right_projection =
            ((200.0 - rect_br.x1_pixels).mul_add(dx, (100.0 - rect_br.y1_pixels) * dy)) / length_sq;
        assert_close(top_right_projection, 0.5, "top-right midpoint");
        assert_close(bottom_left_projection, 0.5, "bottom-left midpoint");
        assert_close(top_left_projection, 0.0, "top-left start");
        assert_close(bottom_right_projection, 1.0, "bottom-right end");
    }

    #[test]
    fn normalizes_gradient_stops_with_interpolation_and_monotonic_clamping() {
        let BackgroundSpec::LinearGradient(three_even) =
            parse_background("linear-gradient(#111, #222, #333)").expect("3 stops")
        else {
            panic!("expected LinearGradient");
        };
        let stops_three = resolve_gradient_stops(&three_even.stops);
        assert_close(stops_three[0].offset, 0.0, "stop 0");
        assert_close(stops_three[1].offset, 0.5, "stop 1");
        assert_close(stops_three[2].offset, 1.0, "stop 2");

        let BackgroundSpec::LinearGradient(mixed) =
            parse_background("linear-gradient(#111 20%, #222, #333, #444 80%)").expect("mixed")
        else {
            panic!("expected LinearGradient");
        };
        let stops_mixed = resolve_gradient_stops(&mixed.stops);
        assert_close(stops_mixed[0].offset, 0.2, "mixed 0");
        assert_close(stops_mixed[1].offset, 0.4, "mixed 1");
        assert_close(stops_mixed[2].offset, 0.6, "mixed 2");
        assert_close(stops_mixed[3].offset, 0.8, "mixed 3");

        // Out-of-order stop is clamped up to preceding max (CSS hard stop behavior).
        let BackgroundSpec::LinearGradient(clamped) =
            parse_background("linear-gradient(#111 70%, #222, #333 30%, #444)").expect("clamped")
        else {
            panic!("expected LinearGradient");
        };
        let stops_clamped = resolve_gradient_stops(&clamped.stops);
        assert_close(stops_clamped[0].offset, 0.7, "clamped 0");
        assert_close(stops_clamped[1].offset, 0.7, "clamped 1");
        assert_close(stops_clamped[2].offset, 0.7, "clamped 2");
        assert_close(stops_clamped[3].offset, 1.0, "clamped 3");
    }

    #[test]
    fn resolves_canvas_layout_with_uniform_padding_shadow_and_transparent_collapse() {
        let chrome = default_dark_chrome();
        let frame = WindowFrameLayout {
            frame_width_pixels: 400.0,
            frame_height_pixels: 200.0,
            viewport_origin_x_pixels: 16.0,
            viewport_origin_y_pixels: 48.0,
        };

        let gradient = parse_background("linear-gradient(to right, #111, #222)").expect("gradient");
        let styled = resolve_canvas_style(&gradient, 24, true, &chrome);
        let layout = styled.layout_for_frame(frame);
        assert_close(layout.canvas_width_pixels, 448.0, "canvas width");
        assert_close(layout.canvas_height_pixels, 248.0, "canvas height");
        assert_close(layout.window_origin_x_pixels, 24.0, "window origin x");
        assert_close(layout.window_origin_y_pixels, 24.0, "window origin y");
        assert_eq!(layout.shadow, Some(chrome.shadow));

        let ResolvedBackdrop::LinearGradient(projected) = layout.backdrop else {
            panic!("expected LinearGradient backdrop");
        };
        assert_close(projected.x1_pixels, 0.0, "projected x1");
        assert_close(projected.x2_pixels, 448.0, "projected x2");

        // Zero-alpha hex collapses to Transparent, and show_shadow = false drops shadow.
        let zero_alpha = parse_background("#11223300").expect("zero alpha");
        let no_shadow = resolve_canvas_style(&zero_alpha, 0, false, &chrome);
        let tight_layout = no_shadow.layout_for_frame(frame);
        assert_close(tight_layout.canvas_width_pixels, 400.0, "tight width");
        assert_close(tight_layout.canvas_height_pixels, 200.0, "tight height");
        assert_close(tight_layout.window_origin_x_pixels, 0.0, "tight origin x");
        assert_close(tight_layout.window_origin_y_pixels, 0.0, "tight origin y");
        assert_eq!(tight_layout.backdrop, ResolvedBackdrop::Transparent);
        assert_eq!(tight_layout.shadow, None);
    }
}
