use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::Arc;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree, fontdb};
use serde_json::Value;

const fn snaptty_bin() -> &'static str {
    env!("CARGO_BIN_EXE_snaptty")
}

fn echo_command_args(text: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        vec![
            String::from("cmd"),
            String::from("/C"),
            format!("echo {text}"),
        ]
    }
    #[cfg(not(windows))]
    {
        vec![String::from("echo"), String::from(text)]
    }
}

fn echo_and_exit_command_args(text: &str, code: u8) -> Vec<String> {
    #[cfg(windows)]
    {
        vec![
            String::from("cmd"),
            String::from("/C"),
            format!("echo {text} & exit {code}"),
        ]
    }
    #[cfg(not(windows))]
    {
        vec![
            String::from("sh"),
            String::from("-c"),
            format!("echo {text}; exit {code}"),
        ]
    }
}

fn run_ansi_capture(
    base_args: &[&str],
    sh_script: &str,
    piped_bytes: &[u8],
) -> std::process::Output {
    #[cfg(not(windows))]
    {
        let _ = piped_bytes;
        let mut cmd_args = base_args.to_vec();
        cmd_args.extend(["--", "sh", "-c", sh_script]);
        Command::new(snaptty_bin())
            .args(&cmd_args)
            .output()
            .expect("run snaptty binary")
    }
    #[cfg(windows)]
    {
        let _ = sh_script;
        run_piped_capture(base_args, piped_bytes)
    }
}

#[test]
fn cli_renders_svg_with_ansi_gradient_truncation_and_osc_title() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let svg_path = temp_dir.path().join("nested/capture.svg");

    let output = run_ansi_capture(
        &[
            "--no-config",
            "-o",
            svg_path.to_str().expect("utf-8 svg path"),
            "--max-rows",
            "2",
            "--background",
            "linear-gradient(135deg, #667eea, #764ba2)",
            "--padding",
            "20",
        ],
        "printf '\\033]2;Custom OSC Title\\007\\033[32mgreen\\033[0m\\n'; seq 2 4 | sed 's/^/out-line-/'",
        b"\x1b]2;Custom OSC Title\x07\x1b[32mgreen\x1b[0m\nout-line-2\nout-line-3\nout-line-4\n",
    );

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
    let nerd_input = b"\x1b[36m\xee\x82\xb0 \xef\x81\xbb folder\x1b[0m\n";

    for (path, scale) in [(&png_1x_path, "1"), (&png_2x_path, "2")] {
        let output = run_ansi_capture(
            &[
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
            ],
            script,
            nerd_input,
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let blank_output = run_ansi_capture(
        &[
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
        ],
        "true",
        b"",
    );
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
    let echo_args = echo_command_args("hi");
    let mut cmd_args = vec![
        "--no-config",
        "--font",
        "/nonexistent/snaptty-font.ttf",
        "-o",
        out_path.to_str().expect("utf-8 path"),
        "--",
    ];
    cmd_args.extend(echo_args.iter().map(String::as_str));

    let missing_font = Command::new(snaptty_bin())
        .args(&cmd_args)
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

fn assert_distinct_window_theme_renders(cases: &[(&str, &[&str])]) {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let mut rendered_pngs: Vec<(&str, Vec<u8>)> = Vec::new();

    for (label, args) in cases {
        let svg_path = temp_dir.path().join(format!("{label}.svg"));
        let png_path = temp_dir.path().join(format!("{label}.png"));

        let echo_args = echo_command_args("hello");
        for out_path in [&svg_path, &png_path] {
            let mut cmd_args = vec!["--no-config"];
            cmd_args.extend(args.iter().copied());
            cmd_args.extend([
                "--output",
                out_path.to_str().expect("utf-8 output path"),
                "--",
            ]);
            cmd_args.extend(echo_args.iter().map(String::as_str));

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
fn cli_renders_platform_window_themes_as_valid_svgs_and_pngs() {
    assert_distinct_window_theme_renders(&[
        (
            "macos-dark",
            &[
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
            &[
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
            &[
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
            &[
                "--window-theme",
                "linux",
                "--window-mode",
                "dark",
                "--theme",
                "default-dark",
                "--title=git status",
            ],
        ),
        (
            "teletype-dark",
            &[
                "--window-theme",
                "teletype",
                "--window-mode",
                "dark",
                "--theme",
                "default-dark",
                "--title=cargo test --workspace",
            ],
        ),
        (
            "teletype-light",
            &[
                "--window-theme",
                "teletype",
                "--window-mode",
                "light",
                "--theme",
                "default-light",
                "--title=cargo test --workspace",
            ],
        ),
        (
            "teletype-no-title-dark",
            &[
                "--window-theme",
                "teletype",
                "--window-mode",
                "dark",
                "--theme",
                "default-dark",
                "--no-title",
            ],
        ),
    ]);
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
    let box_input = concat!(
        "\x1b[38;2;97;175;239m████\x1b[0m  \x1b[2m┌─┐\x1b[0m\n",
        "\x1b[38;2;97;175;239m████\x1b[0m  \x1b[2m│ │\x1b[0m\n",
        "\x1b[38;2;97;175;239m████\x1b[0m  \x1b[2m└─┘\x1b[0m\n",
        "\x1b[38;2;255;255;255;48;2;40;44;52m▀▄\x1b[0m  ╱╲\n",
    )
    .as_bytes();

    for out_path in [&svg_path, &png_path] {
        let output = run_ansi_capture(
            &[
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
            ],
            script,
            box_input,
        );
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

fn run_piped_capture(args: &[&str], stdin_bytes: &[u8]) -> std::process::Output {
    let mut child = Command::new(snaptty_bin())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn snaptty for piped stdin");

    if !stdin_bytes.is_empty() {
        child
            .stdin
            .as_mut()
            .expect("piped stdin")
            .write_all(stdin_bytes)
            .expect("write piped stdin");
    }
    drop(child.stdin.take());

    child.wait_with_output().expect("wait for snaptty")
}

#[test]
fn cli_renders_piped_stdin_without_staircasing_or_prompt() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let svg_path = temp_dir.path().join("piped.svg");
    let png_path = temp_dir.path().join("piped.png");
    let piped_input = b"\x1b[32mfirst-line\x1b[0m\nsecond-line\n";

    for out_path in [&svg_path, &png_path] {
        let output = run_piped_capture(
            &[
                "--no-config",
                "-o",
                out_path.to_str().expect("utf-8 output path"),
            ],
            piped_input,
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "piped stdin failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"");
        assert_eq!(output.stderr, b"");
    }

    let svg = std::fs::read_to_string(&svg_path).expect("read piped SVG");
    assert!(svg.contains("first-line"));
    assert!(svg.contains("second-line"));
    assert!(!svg.contains("stdin"));
    assert!(!svg.contains("$ "));

    // Both lines must start at the same `<tspan x="...">` coordinate (no LF staircasing).
    let first_x = svg
        .lines()
        .find(|line| line.contains("first-line"))
        .and_then(|line| line.split("<tspan x=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .expect("tspan x coordinate on first-line");
    let second_x = svg
        .lines()
        .find(|line| line.contains("second-line"))
        .and_then(|line| line.split("<tspan x=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .expect("tspan x coordinate on second-line");
    assert_eq!(
        first_x, second_x,
        "expected aligned column 0 for piped LF lines, got {first_x} vs {second_x}"
    );

    let png_bytes = std::fs::read(&png_path).expect("read piped PNG");
    let pixmap = Pixmap::decode_png(&png_bytes).expect("decode piped PNG");
    assert!(pixmap.width() > 0 && pixmap.height() > 0);
}

#[test]
fn cli_renders_piped_stdin_titles_and_empty_input() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let osc_svg_path = temp_dir.path().join("piped-osc.svg");
    let explicit_svg_path = temp_dir.path().join("piped-explicit.svg");
    let empty_png_path = temp_dir.path().join("piped-empty.png");

    let osc_input = b"\x1b]2;Piped OSC Title\x07body-line\n";
    let osc_output = run_piped_capture(
        &[
            "--no-config",
            "-o",
            osc_svg_path.to_str().expect("utf-8 path"),
        ],
        osc_input,
    );
    assert_eq!(osc_output.status.code(), Some(0));

    let explicit_output = run_piped_capture(
        &[
            "--no-config",
            "-o",
            explicit_svg_path.to_str().expect("utf-8 path"),
            "--title=Explicit Piped",
        ],
        osc_input,
    );
    assert_eq!(explicit_output.status.code(), Some(0));

    let osc_svg = std::fs::read_to_string(&osc_svg_path).expect("read osc SVG");
    assert!(osc_svg.contains("Piped OSC Title"));

    let explicit_svg = std::fs::read_to_string(&explicit_svg_path).expect("read explicit SVG");
    assert!(explicit_svg.contains("Explicit Piped"));
    assert!(!explicit_svg.contains("Piped OSC Title"));

    let empty_output = run_piped_capture(
        &[
            "--no-config",
            "-o",
            empty_png_path.to_str().expect("utf-8 empty png path"),
        ],
        b"",
    );
    assert_eq!(empty_output.status.code(), Some(0));
    assert_eq!(empty_output.stdout, b"");
    let empty_pixmap =
        Pixmap::decode_png(&std::fs::read(&empty_png_path).expect("read empty piped PNG"))
            .expect("decode empty piped PNG");
    assert!(empty_pixmap.width() > 0 && empty_pixmap.height() > 0);
}

#[test]
fn cli_outlines_svg_text_into_font_independent_paths_and_ignores_png() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let svg_path = temp_dir.path().join("outlined.svg");
    let png_path = temp_dir.path().join("ignored-outline.png");

    let svg_output = run_ansi_capture(
        &[
            "--no-config",
            "--outline-text",
            "-o",
            svg_path.to_str().expect("utf-8 svg path"),
        ],
        "printf '\\033[36moutlined-hello\\033[0m\\n'",
        b"\x1b[36moutlined-hello\x1b[0m\n",
    );

    assert_eq!(
        svg_output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&svg_output.stderr)
    );
    assert_eq!(svg_output.stdout, b"");

    let svg = std::fs::read_to_string(&svg_path).expect("read outlined SVG");
    assert!(!svg.contains("<text"));
    assert!(!svg.contains("<tspan"));
    assert!(!svg.contains("font-family="));
    assert!(svg.contains("<path"));

    let empty_options = Options {
        fontdb: Arc::new(fontdb::Database::new()),
        ..Options::default()
    };
    let tree = Tree::from_str(&svg, &empty_options).expect("parse outlined SVG without fonts");
    let size = tree.size();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rendered test SVG dimensions are positive and bounded"
    )]
    let mut pixmap = Pixmap::new(size.width().ceil() as u32, size.height().ceil() as u32)
        .expect("allocate pixmap");
    resvg::render(&tree, Transform::identity(), &mut pixmap.as_mut());

    let cyan_pixels = pixmap
        .pixels()
        .iter()
        .filter(|pixel| pixel.green() > 120 && pixel.blue() > 120 && pixel.red() < 50)
        .count();
    assert!(
        cyan_pixels > 20,
        "expected visible cyan outlined glyph pixels without fonts, found {cyan_pixels}"
    );

    let ok_args = echo_command_args("ok");
    let mut png_args = vec![
        "--no-config",
        "--outline-text",
        "-o",
        png_path.to_str().expect("utf-8 png path"),
        "--",
    ];
    png_args.extend(ok_args.iter().map(String::as_str));

    let png_output = Command::new(snaptty_bin())
        .args(&png_args)
        .output()
        .expect("run snaptty with --outline-text for PNG");
    assert_eq!(png_output.status.code(), Some(0));
    assert_eq!(png_output.stdout, b"");
    let pixmap =
        Pixmap::decode_png(&std::fs::read(&png_path).expect("read png")).expect("decode PNG");
    assert!(pixmap.width() > 0 && pixmap.height() > 0);
}

#[test]
fn cli_emits_structured_json_for_png_and_svg_captures() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let png_path = temp_dir.path().join("meta.png");
    let svg_path = temp_dir.path().join("meta.svg");

    let json_png_args = echo_command_args("json-png");
    let mut png_cmd_args = vec![
        "--no-config",
        "--json",
        "-o",
        png_path.to_str().expect("utf-8 png path"),
        "--",
    ];
    png_cmd_args.extend(json_png_args.iter().map(String::as_str));

    let png_run = Command::new(snaptty_bin())
        .args(&png_cmd_args)
        .output()
        .expect("run snaptty --json for PNG");
    assert_eq!(png_run.status.code(), Some(0));
    assert_eq!(png_run.stderr, b"");
    let png_stdout = String::from_utf8(png_run.stdout).expect("utf-8 stdout");
    assert_eq!(png_stdout.lines().count(), 1);
    let png_meta: Value = serde_json::from_str(&png_stdout).expect("valid PNG JSON");
    let png_bytes = std::fs::read(&png_path).expect("read meta.png");
    let png_pixmap = Pixmap::decode_png(&png_bytes).expect("decode meta.png");
    assert_eq!(png_meta["output"]["file"]["format"], "png");
    assert_eq!(png_meta["output"]["file"]["bytes"], png_bytes.len());
    assert_eq!(png_meta["output"]["file"]["outlined_text"], false);
    assert_eq!(png_meta["dimensions"]["pixel_width"], png_pixmap.width());
    assert_eq!(png_meta["dimensions"]["pixel_height"], png_pixmap.height());
    assert_eq!(png_meta["dimensions"]["scale"], 2);
    assert_eq!(png_meta["capture"]["source"], "command");
    assert_eq!(png_meta["capture"]["exit_code"], 0);
    assert_eq!(png_meta["capture"]["process_exit_code"], 0);

    let svg_run = run_ansi_capture(
        &[
            "--no-config",
            "--json",
            "--outline-text",
            "--max-rows",
            "1",
            "-o",
            svg_path.to_str().expect("utf-8 svg path"),
        ],
        "printf '\\033]2;SVG JSON Title\\007line-1\\nline-2\\nline-3\\n'",
        b"\x1b]2;SVG JSON Title\x07line-1\nline-2\nline-3\n",
    );
    assert_eq!(svg_run.status.code(), Some(0));
    let svg_meta: Value = serde_json::from_slice(&svg_run.stdout).expect("valid SVG JSON");
    assert_eq!(svg_meta["output"]["file"]["format"], "svg");
    assert_eq!(svg_meta["output"]["file"]["outlined_text"], true);
    assert_eq!(svg_meta["dimensions"]["pixel_width"], Value::Null);
    assert_eq!(svg_meta["dimensions"]["pixel_height"], Value::Null);
    assert_eq!(svg_meta["dimensions"]["scale"], Value::Null);
    assert_eq!(svg_meta["terminal"]["truncated_rows"], 2);
    assert_eq!(svg_meta["terminal"]["title"], "SVG JSON Title");
}

#[test]
fn cli_emits_structured_json_for_exit_codes_stdin_and_errors() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let nonzero_path = temp_dir.path().join("nonzero.png");
    let ignored_path = temp_dir.path().join("ignored.png");
    let stdin_path = temp_dir.path().join("stdin.png");

    let failing_args = echo_and_exit_command_args("failing", 7);
    let mut nonzero_cmd_args = vec![
        "--no-config",
        "--json",
        "-o",
        nonzero_path.to_str().expect("utf-8 nonzero path"),
        "--",
    ];
    nonzero_cmd_args.extend(failing_args.iter().map(String::as_str));

    let nonzero_run = Command::new(snaptty_bin())
        .args(&nonzero_cmd_args)
        .output()
        .expect("run snaptty --json with failing command");
    assert_eq!(nonzero_run.status.code(), Some(7));
    assert!(nonzero_path.exists());
    let nonzero_meta: Value =
        serde_json::from_slice(&nonzero_run.stdout).expect("valid nonzero JSON");
    assert_eq!(nonzero_meta["capture"]["exit_code"], 7);
    assert_eq!(nonzero_meta["capture"]["ignored_exit_code"], false);
    assert_eq!(nonzero_meta["capture"]["process_exit_code"], 7);

    let mut ignored_cmd_args = vec![
        "--no-config",
        "--json",
        "--ignore-exit-code",
        "-o",
        ignored_path.to_str().expect("utf-8 ignored path"),
        "--",
    ];
    ignored_cmd_args.extend(failing_args.iter().map(String::as_str));

    let ignored_run = Command::new(snaptty_bin())
        .args(&ignored_cmd_args)
        .output()
        .expect("run snaptty --json with --ignore-exit-code");
    assert_eq!(ignored_run.status.code(), Some(0));
    let ignored_meta: Value =
        serde_json::from_slice(&ignored_run.stdout).expect("valid ignored JSON");
    assert_eq!(ignored_meta["capture"]["exit_code"], 7);
    assert_eq!(ignored_meta["capture"]["ignored_exit_code"], true);
    assert_eq!(ignored_meta["capture"]["process_exit_code"], 0);

    let stdin_run = run_piped_capture(
        &[
            "--no-config",
            "--json",
            "-o",
            stdin_path.to_str().expect("utf-8 stdin path"),
        ],
        b"piped-json\n",
    );
    assert_eq!(stdin_run.status.code(), Some(0));
    let stdin_meta: Value = serde_json::from_slice(&stdin_run.stdout).expect("valid stdin JSON");
    assert_eq!(stdin_meta["capture"]["source"], "stdin");
    assert_eq!(stdin_meta["capture"]["exit_code"], Value::Null);
    assert_eq!(stdin_meta["terminal"]["prompt_rows"], 0);
    assert_eq!(stdin_meta["capture"]["process_exit_code"], 0);

    let error_echo_args = echo_command_args("hi");
    let unused_path = temp_dir.path().join("unused.png");
    let mut error_cmd_args = vec![
        "--no-config",
        "--json",
        "--theme",
        "nonexistent-snaptty-theme-xyz",
        "-o",
        unused_path.to_str().expect("utf-8 path"),
        "--",
    ];
    error_cmd_args.extend(error_echo_args.iter().map(String::as_str));

    let error_run = Command::new(snaptty_bin())
        .args(&error_cmd_args)
        .output()
        .expect("run snaptty --json with invalid theme");
    assert_ne!(error_run.status.code(), Some(0));
    assert_eq!(error_run.stdout, b"");
    assert_ne!(error_run.stderr, b"");
}

#[test]
fn cli_supports_discovery_json_and_shell_completions() {
    let themes_run = Command::new(snaptty_bin())
        .args(["--list-themes", "--json"])
        .output()
        .expect("run --list-themes --json");
    assert_eq!(themes_run.status.code(), Some(0));
    assert_eq!(themes_run.stderr, b"");
    let themes_json: Value =
        serde_json::from_slice(&themes_run.stdout).expect("valid --list-themes JSON");
    let themes = themes_json["themes"].as_array().expect("themes array");
    assert!(themes.iter().any(|entry| entry["name"] == "default-dark"));

    let window_themes_plain_run = Command::new(snaptty_bin())
        .args(["--list-window-themes"])
        .output()
        .expect("run --list-window-themes");
    assert_eq!(window_themes_plain_run.status.code(), Some(0));
    assert_eq!(window_themes_plain_run.stderr, b"");
    let window_plain =
        String::from_utf8(window_themes_plain_run.stdout).expect("valid UTF-8 window theme list");
    assert!(!window_plain.contains('\x1b'));
    assert!(window_plain.starts_with("Window Themes (5) [auto, light, dark]\n"));
    assert!(window_plain.contains("generic   default"));
    for name in ["generic", "macos", "windows", "linux", "teletype"] {
        assert!(window_plain.contains(name));
    }

    let window_themes_run = Command::new(snaptty_bin())
        .args(["--list-window-themes", "--json"])
        .output()
        .expect("run --list-window-themes --json");
    assert_eq!(window_themes_run.status.code(), Some(0));
    assert_eq!(window_themes_run.stderr, b"");
    let window_json: Value =
        serde_json::from_slice(&window_themes_run.stdout).expect("valid --list-window-themes JSON");
    assert_eq!(
        window_json["window_themes"].as_array().map(Vec::len),
        Some(5)
    );

    for shell in ["bash", "zsh", "fish", "powershell"] {
        let comp_run = Command::new(snaptty_bin())
            .args(["--completions", shell])
            .output()
            .expect("run --completions");
        assert_eq!(comp_run.status.code(), Some(0));
        assert_eq!(comp_run.stderr, b"");
        let script = String::from_utf8(comp_run.stdout).expect("valid UTF-8 completion script");
        assert_ne!(script.trim(), "");
        assert!(script.contains("snaptty"));
    }
}
