use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
#[cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use base64::Engine as _;
#[cfg(unix)]
use snaptty::cli::TimeoutSetting;
#[cfg(unix)]
use snaptty::clipboard::{
    ClipboardBackend, ClipboardImage, LinuxClipboardTool, copy_image, copy_via_linux_tool,
    copy_via_wsl_powershell,
};

#[cfg(unix)]
const SAMPLE_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDRsample-png-payload";

#[cfg(unix)]
fn write_executable_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).expect("write script");
    let mut permissions = fs::metadata(&path).expect("script metadata").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).expect("chmod +x script");
    path
}

#[cfg(unix)]
#[test]
fn fake_wl_copy_and_xclip_receive_png_and_do_not_hang_on_forked_daemons() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let wl_args_path = temp_dir.path().join("wl-args.txt");
    let wl_data_path = temp_dir.path().join("wl-data.png");
    let wl_copy_exe = write_executable_script(
        temp_dir.path(),
        "wl-copy",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > \"{}\"\ncat > \"{}\"\nsleep 2 &\n",
            wl_args_path.display(),
            wl_data_path.display()
        ),
    );

    let start_wl = Instant::now();
    copy_via_linux_tool(
        &LinuxClipboardTool::WlCopy {
            executable: wl_copy_exe,
        },
        SAMPLE_PNG,
        TimeoutSetting::Limited(Duration::from_secs(5)),
    )
    .expect("fake wl-copy succeeds");
    assert!(
        start_wl.elapsed() < Duration::from_secs(2),
        "wl-copy waited on background daemon"
    );
    assert_eq!(
        fs::read_to_string(&wl_args_path)
            .expect("read wl args")
            .trim(),
        "--type image/png"
    );
    assert_eq!(fs::read(&wl_data_path).expect("read wl data"), SAMPLE_PNG);

    let xclip_args_path = temp_dir.path().join("xclip-args.txt");
    let xclip_data_path = temp_dir.path().join("xclip-data.png");
    let xclip_exe = write_executable_script(
        temp_dir.path(),
        "xclip",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > \"{}\"\ncat > \"{}\"\n# Keep inherited stdout/stderr open in a background child like xclip does.\nsleep 2 &\n",
            xclip_args_path.display(),
            xclip_data_path.display()
        ),
    );

    let start_xclip = Instant::now();
    copy_via_linux_tool(
        &LinuxClipboardTool::Xclip {
            executable: xclip_exe,
        },
        SAMPLE_PNG,
        TimeoutSetting::Limited(Duration::from_secs(5)),
    )
    .expect("fake xclip succeeds");
    assert!(
        start_xclip.elapsed() < Duration::from_secs(2),
        "xclip waited on background daemon holding fds"
    );
    assert_eq!(
        fs::read_to_string(&xclip_args_path)
            .expect("read xclip args")
            .trim(),
        "-selection clipboard -t image/png"
    );
    assert_eq!(
        fs::read(&xclip_data_path).expect("read xclip data"),
        SAMPLE_PNG
    );
}

#[cfg(unix)]
#[test]
fn fake_wsl_powershell_decodes_base64_and_propagates_stderr_and_fallback() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let ps_args_path = temp_dir.path().join("ps-args.txt");
    let ps_b64_path = temp_dir.path().join("ps-b64.txt");

    let ps_ok_exe = write_executable_script(
        temp_dir.path(),
        "powershell.exe",
        &format!(
            "#!/bin/sh\nprintf '%s|%s|%s|%s|%s\\n' \"$1\" \"$2\" \"$3\" \"$4\" \"$5\" > \"{}\"\ncat > \"{}\"\n",
            ps_args_path.display(),
            ps_b64_path.display()
        ),
    );

    copy_via_wsl_powershell(
        &ps_ok_exe,
        SAMPLE_PNG,
        TimeoutSetting::Limited(Duration::from_secs(5)),
    )
    .expect("fake powershell succeeds");

    let recorded_args = fs::read_to_string(&ps_args_path).expect("read ps args");
    assert!(recorded_args.starts_with("-NoProfile|-NonInteractive|-STA|-EncodedCommand|"));
    let encoded_arg = recorded_args
        .trim_end_matches('\n')
        .split('|')
        .nth(4)
        .expect("5th argument is encoded script");
    let utf16_le_bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded_arg)
        .expect("decode encoded command base64");
    let (chunks, remainder) = utf16_le_bytes.as_chunks::<2>();
    assert_eq!(remainder, [0_u8; 0]);
    let code_units: Vec<u16> = chunks.iter().copied().map(u16::from_le_bytes).collect();
    let decoded_script = String::from_utf16(&code_units).expect("valid UTF-16LE");
    assert_eq!(decoded_script, snaptty::clipboard::wsl_powershell_script());
    assert!(decoded_script.contains("(@($input) -join '').Trim()"));
    assert!(decoded_script.contains("SetData('PNG'"));

    let recorded_b64 = fs::read_to_string(&ps_b64_path).expect("read ps b64");
    assert!(recorded_b64.ends_with('\n'));
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(recorded_b64.trim())
        .expect("decode base64 payload");
    assert_eq!(decoded, SAMPLE_PNG);

    let ps_fail_exe = write_executable_script(
        temp_dir.path(),
        "powershell-fail.exe",
        "#!/bin/sh\ncat >/dev/null\necho 'simulated COM STA error' >&2\nexit 1\n",
    );
    let err = copy_via_wsl_powershell(
        &ps_fail_exe,
        SAMPLE_PNG,
        TimeoutSetting::Limited(Duration::from_secs(5)),
    )
    .expect_err("failing powershell should error");
    assert!(
        err.to_string().contains("simulated COM STA error"),
        "unexpected error: {err}"
    );

    let fallback_data_path = temp_dir.path().join("fallback.png");
    let fallback_wl_copy = write_executable_script(
        temp_dir.path(),
        "wl-copy-fallback",
        &format!("#!/bin/sh\ncat > \"{}\"\n", fallback_data_path.display()),
    );
    let backend = ClipboardBackend::WslPowerShell {
        executable: ps_fail_exe,
        fallback: Some(LinuxClipboardTool::WlCopy {
            executable: fallback_wl_copy,
        }),
    };
    let image = ClipboardImage {
        png_bytes: SAMPLE_PNG,
        width_pixels: 1,
        height_pixels: 1,
        straight_rgba_bytes: None,
    };
    copy_image(
        &backend,
        &image,
        TimeoutSetting::Limited(Duration::from_secs(5)),
    )
    .expect("WSL runtime failure falls back to WSLg wl-copy");
    assert_eq!(
        fs::read(&fallback_data_path).expect("read fallback png"),
        SAMPLE_PNG
    );
}

#[cfg(unix)]
#[test]
fn large_payload_timeouts_and_early_exit_truncation_do_not_deadlock() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    // Exceed typical 64 KiB OS pipe buffer so synchronous stdin writes would block forever.
    let large_png = vec![0xAB_u8; 256 * 1024];

    // Sleeping Linux clipboard tool that never drains stdin.
    let slow_wl_copy =
        write_executable_script(temp_dir.path(), "slow-wl-copy", "#!/bin/sh\nsleep 5\n");
    let wl_start = Instant::now();
    let wl_err = copy_via_linux_tool(
        &LinuxClipboardTool::WlCopy {
            executable: slow_wl_copy,
        },
        &large_png,
        TimeoutSetting::Limited(Duration::from_millis(150)),
    )
    .expect_err("slow linux tool with large payload should time out");
    assert!(wl_err.to_string().contains("timed out"), "err: {wl_err}");
    assert!(
        wl_start.elapsed() < Duration::from_secs(2),
        "timeout waited too long on saturated pipe"
    );

    // Sleeping WSL PowerShell tool that also leaks a stderr-holding child.
    let slow_ps = write_executable_script(
        temp_dir.path(),
        "slow-powershell.exe",
        "#!/bin/sh\nsleep 5 &\nsleep 5\n",
    );
    let ps_start = Instant::now();
    let ps_err = copy_via_wsl_powershell(
        &slow_ps,
        &large_png,
        TimeoutSetting::Limited(Duration::from_millis(150)),
    )
    .expect_err("slow powershell with large payload should time out");
    assert!(ps_err.to_string().contains("timed out"), "err: {ps_err}");
    assert!(
        ps_start.elapsed() < Duration::from_secs(2),
        "powershell timeout blocked on stdin or leaked stderr"
    );

    // Child exits 0 immediately without draining stdin -> BrokenPipe must error, not silently pass.
    let early_zero_exit =
        write_executable_script(temp_dir.path(), "early-zero", "#!/bin/sh\nexit 0\n");
    let truncated_err = copy_via_linux_tool(
        &LinuxClipboardTool::WlCopy {
            executable: early_zero_exit,
        },
        &large_png,
        TimeoutSetting::Limited(Duration::from_secs(5)),
    )
    .expect_err("premature exit 0 without draining large stdin should fail");
    assert!(
        truncated_err
            .to_string()
            .contains("Failed to write PNG data"),
        "unexpected error: {truncated_err}"
    );
}

#[cfg(unix)]
#[test]
fn disabled_clipboard_timeout_allows_slow_subprocess_to_finish() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let delayed_ps = write_executable_script(
        temp_dir.path(),
        "delayed-powershell.exe",
        "#!/bin/sh\ncat >/dev/null\nsleep 0.05\n",
    );

    copy_via_wsl_powershell(&delayed_ps, SAMPLE_PNG, TimeoutSetting::Disabled)
        .expect("disabled timeout should allow subprocess to finish");
}

#[test]
#[ignore = "mutates the live system clipboard; run explicitly with --ignored"]
fn cli_copies_png_and_combined_outputs_to_live_clipboard() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let png_path = temp_dir.path().join("combined.png");
    let svg_path = temp_dir.path().join("combined.svg");

    let png_and_clipboard = Command::new(env!("CARGO_BIN_EXE_snaptty"))
        .args([
            "--no-config",
            "-o",
            png_path.to_str().expect("utf-8 png path"),
            "-c",
            "--",
            "echo",
            "clipboard-png",
        ])
        .output()
        .expect("run snaptty -o png -c");
    assert_eq!(
        png_and_clipboard.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&png_and_clipboard.stderr)
    );
    let written_png = fs::read(&png_path).expect("read written png");
    assert_eq!(&written_png[..8], b"\x89PNG\r\n\x1a\n");

    #[cfg(target_os = "macos")]
    {
        let pasteboard_png = snaptty::clipboard::read_macos_pasteboard_png()
            .expect("expected PNG bytes on macOS pasteboard");
        assert_eq!(pasteboard_png, written_png);
    }

    let svg_and_clipboard = Command::new(env!("CARGO_BIN_EXE_snaptty"))
        .args([
            "--no-config",
            "-o",
            svg_path.to_str().expect("utf-8 svg path"),
            "-c",
            "--",
            "echo",
            "clipboard-svg",
        ])
        .output()
        .expect("run snaptty -o svg -c");
    assert_eq!(
        svg_and_clipboard.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&svg_and_clipboard.stderr)
    );
    let written_svg = fs::read_to_string(&svg_path).expect("read written svg");
    assert!(written_svg.contains("clipboard-svg"));
}
