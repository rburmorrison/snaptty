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
