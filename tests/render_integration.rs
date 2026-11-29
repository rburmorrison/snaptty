use std::process::Command;

use resvg::tiny_skia::Pixmap;

const fn snaptty_bin() -> &'static str {
    env!("CARGO_BIN_EXE_snaptty")
}

#[test]
fn cli_renders_svg_with_ansi_gradient_truncation_and_osc_title() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let svg_path = temp_dir.path().join("nested/capture.svg");

    let output = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "-o",
            svg_path.to_str().expect("utf-8 svg path"),
            "--max-rows",
            "2",
            "--background",
            "linear-gradient(135deg, #667eea, #764ba2)",
            "--padding",
            "20",
            "--",
            "sh",
            "-c",
            "printf '\\033]2;Custom OSC Title\\007\\033[32mgreen\\033[0m\\n'; seq 2 4 | sed 's/^/out-line-/'",
        ])
        .output()
        .expect("run snaptty binary");

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"");
    assert_eq!(output.stderr, b"");

    let svg = std::fs::read_to_string(&svg_path).expect("read rendered SVG");
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.contains("Custom OSC Title"));
    assert!(svg.contains("<linearGradient id=\"canvas-backdrop\""));
    assert!(svg.contains("<feDropShadow"));
    assert!(svg.contains("green"));
    assert!(svg.contains("out-line-2"));
    assert!(!svg.contains("out-line-3"));
    assert!(svg.contains("… 2 more lines"));
}

#[test]
fn cli_renders_png_with_hidpi_scaling_and_visible_nerd_font_glyphs() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let png_1x_path = temp_dir.path().join("nerd-1x.png");
    let png_2x_path = temp_dir.path().join("nerd-2x.png");
    let blank_path = temp_dir.path().join("blank.png");

    let script = "printf '\\033[36m\\xee\\x82\\xb0 \\xef\\x81\\xbb folder\\033[0m\\n'";

    for (path, scale) in [(&png_1x_path, "1"), (&png_2x_path, "2")] {
        let output = Command::new(snaptty_bin())
            .args([
                "--no-config",
                "--no-prompt",
                "--no-title",
                "--no-shadow",
                "--padding",
                "0",
                "--scale",
                scale,
                "-o",
                path.to_str().expect("utf-8 png path"),
                "--",
                "sh",
                "-c",
                script,
            ])
            .output()
            .expect("run snaptty binary for nerd font PNG");
        assert_eq!(
            output.status.code(),
            Some(0),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let blank_output = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "--no-prompt",
            "--no-title",
            "--no-shadow",
            "--padding",
            "0",
            "--scale",
            "1",
            "--columns",
            "10",
            "--rows",
            "1",
            "-o",
            blank_path.to_str().expect("utf-8 blank png path"),
            "--",
            "sh",
            "-c",
            "true",
        ])
        .output()
        .expect("run snaptty binary for blank comparison");
    assert_eq!(blank_output.status.code(), Some(0));

    let pixmap_1x = Pixmap::decode_png(&std::fs::read(&png_1x_path).expect("read 1x png"))
        .expect("decode 1x png");
    let pixmap_2x = Pixmap::decode_png(&std::fs::read(&png_2x_path).expect("read 2x png"))
        .expect("decode 2x png");
    let pixmap_blank = Pixmap::decode_png(&std::fs::read(&blank_path).expect("read blank png"))
        .expect("decode blank png");

    assert_eq!(pixmap_2x.width(), pixmap_1x.width() * 2);
    assert_eq!(pixmap_2x.height(), pixmap_1x.height() * 2);

    // Confirm cyan (#0dcdcd) pixels were rasterized for the Nerd Font glyphs and ASCII text.
    let cyan_pixels = pixmap_1x
        .pixels()
        .iter()
        .filter(|pixel| pixel.green() > 120 && pixel.blue() > 120 && pixel.red() < 50)
        .count();
    assert!(
        cyan_pixels > 20,
        "expected visible cyan glyph pixels from bundled fonts, found {cyan_pixels}"
    );
    assert_ne!(pixmap_1x.data(), pixmap_blank.data());
}

#[test]
fn cli_reports_clear_error_for_missing_font() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let out_path = temp_dir.path().join("unused.png");

    let missing_font = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "--font",
            "/nonexistent/snaptty-font.ttf",
            "-o",
            out_path.to_str().expect("utf-8 path"),
            "--",
            "echo",
            "hi",
        ])
        .output()
        .expect("run snaptty with missing font");
    assert_ne!(missing_font.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&missing_font.stderr).contains("Failed to read font file"),
        "unexpected stderr: {:?}",
        String::from_utf8_lossy(&missing_font.stderr)
    );
    assert!(!out_path.exists());
}

#[test]
fn cli_renders_platform_window_themes_as_valid_svgs_and_pngs() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let mut rendered_pngs: Vec<(&str, Vec<u8>)> = Vec::new();

    for (label, args) in [
        (
            "macos-dark",
            vec![
                "--window-theme",
                "macos",
                "--window-mode",
                "dark",
                "--theme",
                "default-dark",
                "--title=cargo test --workspace",
            ],
        ),
        (
            "windows-titled-light",
            vec![
                "--window-theme",
                "windows",
                "--window-mode",
                "light",
                "--theme",
                "default-light",
                "--title=cargo clippy --workspace --all-targets -- -D warnings",
            ],
        ),
        (
            "windows-no-title-dark",
            vec![
                "--window-theme",
                "windows",
                "--window-mode",
                "dark",
                "--theme",
                "default-dark",
                "--no-title",
            ],
        ),
        (
            "linux-dark",
            vec![
                "--window-theme",
                "linux",
                "--window-mode",
                "dark",
                "--theme",
                "default-dark",
                "--title=git status",
            ],
        ),
    ] {
        let svg_path = temp_dir.path().join(format!("{label}.svg"));
        let png_path = temp_dir.path().join(format!("{label}.png"));

        for (format_flag, out_path) in [("--output", &svg_path), ("--output", &png_path)] {
            let mut cmd_args = vec!["--no-config"];
            cmd_args.extend(args.iter().copied());
            cmd_args.extend([
                format_flag,
                out_path.to_str().expect("utf-8 output path"),
                "--",
                "echo",
                "hello",
            ]);

            let output = Command::new(snaptty_bin())
                .args(&cmd_args)
                .output()
                .expect("run snaptty binary for platform window theme");
            assert_eq!(
                output.status.code(),
                Some(0),
                "{label} failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let svg = std::fs::read_to_string(&svg_path).expect("read rendered SVG");
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));

        let png_bytes = std::fs::read(&png_path).expect("read rendered PNG");
        let pixmap = Pixmap::decode_png(&png_bytes).expect("decode rendered PNG");
        assert!(pixmap.width() > 0 && pixmap.height() > 0);
        rendered_pngs.push((label, pixmap.data().to_vec()));
    }

    // Confirm all 4 captures produce visually distinct raster outputs.
    for i in 0..rendered_pngs.len() {
        for j in (i + 1)..rendered_pngs.len() {
            assert_ne!(
                rendered_pngs[i].1, rendered_pngs[j].1,
                "expected distinct PNG pixels between {} and {}",
                rendered_pngs[i].0, rendered_pngs[j].0
            );
        }
    }
}

#[test]
fn cli_renders_seamless_box_and_block_primitives_without_gaps_or_dim_knots() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let svg_path = temp_dir.path().join("boxes.svg");
    let png_path = temp_dir.path().join("boxes.png");

    // 3 stacked solid blue blocks, a dim 2-row box, half-block pixel art, and diagonals.
    let script = concat!(
        "printf '\\033[38;2;97;175;239m████\\033[0m  \\033[2m┌─┐\\033[0m\\n';",
        "printf '\\033[38;2;97;175;239m████\\033[0m  \\033[2m│ │\\033[0m\\n';",
        "printf '\\033[38;2;97;175;239m████\\033[0m  \\033[2m└─┘\\033[0m\\n';",
        "printf '\\033[38;2;255;255;255;48;2;40;44;52m▀▄\\033[0m  ╱╲\\n';",
    );

    for out_path in [&svg_path, &png_path] {
        let output = Command::new(snaptty_bin())
            .args([
                "--no-config",
                "--no-prompt",
                "--no-title",
                "--no-shadow",
                "--padding",
                "0",
                "--scale",
                "2",
                "-o",
                out_path.to_str().expect("utf-8 output path"),
                "--",
                "sh",
                "-c",
                script,
            ])
            .output()
            .expect("run snaptty binary for box primitives");
        assert_eq!(
            output.status.code(),
            Some(0),
            "snaptty failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let svg = std::fs::read_to_string(&svg_path).expect("read rendered SVG");
    assert!(svg.contains("<path d=\"M"));
    for raw_glyph in ['┌', '─', '│', '█', '▀', '▄', '╱', '╲'] {
        assert!(
            !svg.contains(raw_glyph),
            "expected `{raw_glyph}` to be emitted as SVG vector primitive rather than text:\n{svg}"
        );
    }

    let pixmap = Pixmap::decode_png(&std::fs::read(&png_path).expect("read rendered PNG"))
        .expect("decode rendered PNG");
    let width = pixmap.width();
    let height = pixmap.height();

    // Stacked blue solid blocks (#61afef = 97, 175, 239) must form a single gap-free vertical band.
    let mut blue_rows: Vec<u32> = Vec::new();
    for y in 0..height {
        let blue_pixels = (0..width)
            .filter(|&x| {
                let Some(px) = pixmap.pixel(x, y) else {
                    return false;
                };
                px.red() > 80 && px.red() < 115 && px.green() > 160 && px.blue() > 220
            })
            .count();
        if blue_pixels >= 40 {
            blue_rows.push(y);
        }
    }
    assert!(
        blue_rows.len() > 100,
        "expected 3 stacked rows (~117px at 2x) of solid blue blocks, found {} rows",
        blue_rows.len()
    );
    for pair in blue_rows.windows(2) {
        assert_eq!(
            pair[1],
            pair[0] + 1,
            "unexpected horizontal gap between stacked solid block rows at y={}..{}",
            pair[0],
            pair[1]
        );
    }

    // Dim box (0.6 opacity on #dddddd over #151515) must never double-composite (> ~145) at row seams.
    let mut max_dim_red_on_left_wall = 0_u8;
    for y in 20..height.saturating_sub(20) {
        for x in (width / 3)..width {
            let Some(px) = pixmap.pixel(x, y) else {
                continue;
            };
            // Dim gray pixels have R == G == B (within 2) and exceed the #151515 (21) background.
            if px.red() > 40
                && px.red().abs_diff(px.green()) <= 2
                && px.green().abs_diff(px.blue()) <= 2
                && x < (width * 2 / 3)
                && y < (height * 3 / 4)
            {
                max_dim_red_on_left_wall = max_dim_red_on_left_wall.max(px.red());
            }
        }
    }
    assert!(
        (100..=150).contains(&max_dim_red_on_left_wall),
        "expected uniform single-pass dim gray (~133) with no double-alpha overlap knot, saw max R={max_dim_red_on_left_wall}"
    );
}
