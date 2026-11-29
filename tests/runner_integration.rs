use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use snaptty::cli::{CommandInvocation, ShellProgram, TimeoutSetting};
#[cfg(unix)]
use snaptty::runner::TerminalQueryColors;
use snaptty::runner::{DEFAULT_MAX_CAPTURE_BYTES, PtyDimensions, RunnerConfig, execute};
#[cfg(unix)]
use snaptty::theme::RgbColor;

const fn default_dimensions() -> PtyDimensions {
    PtyDimensions {
        rows: 40,
        columns: 100,
    }
}

const fn snaptty_bin() -> &'static str {
    env!("CARGO_BIN_EXE_snaptty")
}

#[test]
fn runner_captures_direct_command_output_and_exit_code() {
    #[cfg(windows)]
    let (program, arguments) = (
        String::from("cmd.exe"),
        vec![String::from("/C"), String::from("echo hello snaptty")],
    );
    #[cfg(not(windows))]
    let (program, arguments) = (
        String::from("sh"),
        vec![
            String::from("-c"),
            String::from("printf 'hello snaptty\\n'"),
        ],
    );

    let config = RunnerConfig {
        command: CommandInvocation::Direct { program, arguments },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let capture = execute(&config).expect("direct command succeeds");
    assert_eq!(capture.exit_status.exit_code, 0);
    assert_eq!(capture.exit_status.signal, None);

    let text = String::from_utf8_lossy(&capture.bytes);
    assert!(
        text.contains("hello snaptty"),
        "unexpected output: {text:?}"
    );
}

#[cfg(unix)]
#[test]
fn runner_configures_real_pty_environment_and_dimensions() {
    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from("sh"),
            arguments: vec![
                String::from("-c"),
                String::from(
                    "[ -t 1 ] && echo TTY_OK; \
                     echo TERM=$TERM; \
                     echo COLORTERM=$COLORTERM; \
                     echo PAGER=$PAGER; \
                     echo GIT_PAGER=$GIT_PAGER; \
                     echo GIT_TERMINAL_PROMPT=$GIT_TERMINAL_PROMPT; \
                     stty size",
                ),
            ],
        },
        dimensions: PtyDimensions {
            rows: 27,
            columns: 93,
        },
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let capture = execute(&config).expect("tty check succeeds");
    assert!(capture.exit_status.is_success());

    let text = String::from_utf8_lossy(&capture.bytes);
    assert!(
        text.contains("TTY_OK"),
        "expected stdout to be a TTY: {text:?}"
    );
    assert!(text.contains("TERM=xterm-256color"), "{text:?}");
    assert!(text.contains("COLORTERM=truecolor"), "{text:?}");
    assert!(text.contains("PAGER=cat"), "{text:?}");
    assert!(text.contains("GIT_PAGER=cat"), "{text:?}");
    assert!(text.contains("GIT_TERMINAL_PROMPT=0"), "{text:?}");
    assert!(
        text.contains("27 93"),
        "expected 27x93 PTY size in {text:?}"
    );
}

#[test]
fn runner_executes_shell_pipelines() {
    #[cfg(windows)]
    let (shell_command, expected_substring) = ("echo hello | findstr hello", "hello");
    #[cfg(not(windows))]
    let (shell_command, expected_substring) = ("echo hello | tr a-z A-Z", "HELLO");

    let config = RunnerConfig {
        command: CommandInvocation::Shell {
            shell: ShellProgram::Default,
            command: String::from(shell_command),
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let capture = execute(&config).expect("shell pipeline succeeds");
    assert!(capture.exit_status.is_success());

    let text = String::from_utf8_lossy(&capture.bytes);
    assert!(
        text.contains(expected_substring),
        "unexpected shell output: {text:?}"
    );
}

#[cfg(unix)]
#[test]
fn runner_preserves_grouped_arguments_in_direct_mode() {
    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from("sh"),
            arguments: vec![
                String::from("-c"),
                String::from("printf '<%s>' \"$1\""),
                String::from("_"),
                String::from("one two three"),
            ],
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let capture = execute(&config).expect("direct grouped argument succeeds");
    assert!(capture.exit_status.is_success());

    let text = String::from_utf8_lossy(&capture.bytes);
    assert!(
        text.contains("<one two three>"),
        "expected grouped argument to stay intact, got {text:?}"
    );
}

#[cfg(unix)]
#[test]
fn runner_sends_eof_without_echoing_ctrl_d_for_stdin_readers() {
    let started = Instant::now();
    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from("cat"),
            arguments: Vec::new(),
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let capture = execute(&config).expect("cat should receive EOF immediately");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "cat took too long to receive EOF: {:?}",
        started.elapsed()
    );
    assert!(capture.exit_status.is_success());
    assert!(
        capture.bytes.is_empty(),
        "expected empty output without ^D echo, got {:?}",
        String::from_utf8_lossy(&capture.bytes)
    );
}

#[cfg(unix)]
#[test]
fn runner_answers_osc_color_and_da1_queries_without_stalling() {
    let started = Instant::now();
    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from("sh"),
            arguments: vec![
                String::from("-c"),
                String::from(
                    "stty -echo -icanon min 1 time 10 </dev/tty; \
                     printf '\\033]10;?\\007\\033]11;?\\007\\033[c' >/dev/tty; \
                     dd bs=128 count=1 </dev/tty 2>/dev/null | cat -v",
                ),
            ],
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: Some(TerminalQueryColors {
            foreground: RgbColor::new(0x12, 0x34, 0x56),
            background: RgbColor::new(0xab, 0xcd, 0xef),
        }),
    };

    let capture = execute(&config).expect("terminal query command succeeds");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "terminal query child stalled: {:?}",
        started.elapsed()
    );
    assert!(capture.exit_status.is_success());

    let text = String::from_utf8_lossy(&capture.bytes);
    assert!(
        text.contains("10;rgb:1212/3434/5656"),
        "expected OSC 10 foreground reply in {text:?}"
    );
    assert!(
        text.contains("11;rgb:abab/cdcd/efef"),
        "expected OSC 11 background reply in {text:?}"
    );
    assert!(
        text.contains("[?62;c"),
        "expected DA1 sentinel reply in {text:?}"
    );
}

#[test]
fn runner_terminates_direct_and_shell_process_trees_on_timeout() {
    #[cfg(windows)]
    let (direct_program, direct_arguments, shell_sleep_command) = (
        String::from("ping"),
        vec![
            String::from("-n"),
            String::from("11"),
            String::from("127.0.0.1"),
        ],
        "ping -n 11 127.0.0.1",
    );
    #[cfg(not(windows))]
    let (direct_program, direct_arguments, shell_sleep_command) =
        (String::from("sleep"), vec![String::from("10")], "sleep 10");

    let direct_started = Instant::now();
    let direct_config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: direct_program,
            arguments: direct_arguments,
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_millis(200)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let direct_error = execute(&direct_config).expect_err("direct sleep should time out");
    assert!(
        direct_started.elapsed() < Duration::from_secs(2),
        "direct timeout took too long: {:?}",
        direct_started.elapsed()
    );
    assert!(
        direct_error.to_string().contains("timed out"),
        "unexpected timeout error: {direct_error:#}"
    );

    let shell_started = Instant::now();
    let shell_config = RunnerConfig {
        command: CommandInvocation::Shell {
            shell: ShellProgram::Default,
            command: String::from(shell_sleep_command),
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_millis(200)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let shell_error = execute(&shell_config).expect_err("shell sleep should time out");
    assert!(
        shell_started.elapsed() < Duration::from_secs(2),
        "shell timeout took too long: {:?}",
        shell_started.elapsed()
    );
    assert!(
        shell_error.to_string().contains("timed out"),
        "unexpected timeout error: {shell_error:#}"
    );
}

#[cfg(unix)]
#[test]
fn runner_enforces_max_capture_bytes_limit() {
    let started = Instant::now();
    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from("yes"),
            arguments: vec![String::from("snaptty-limit-test")],
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: 1024,
        terminal_colors: None,
    };

    let error = execute(&config).expect_err("yes should hit capture limit");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "capture limit enforcement took too long: {:?}",
        started.elapsed()
    );
    assert!(
        error
            .to_string()
            .contains("maximum capture limit of 1024 bytes"),
        "unexpected limit error: {error:#}"
    );
}

#[test]
fn runner_returns_clear_error_for_missing_executable() {
    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from("snaptty-definitely-missing-executable-12345"),
            arguments: Vec::new(),
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let error = execute(&config).expect_err("missing executable should fail");
    assert!(
        error.to_string().contains("Failed to spawn command"),
        "unexpected spawn error: {error:#}"
    );
}

#[test]
fn cli_binary_writes_screenshots_and_propagates_or_ignores_exit_codes() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let svg_path = temp_dir.path().join("failing.svg");
    let png_path = temp_dir.path().join("ignored.png");

    #[cfg(windows)]
    let (shell_bin, shell_flag, failing_script, ignored_script) = (
        "cmd",
        "/C",
        "echo failing-output & exit 42",
        "echo ignored-output & exit 42",
    );
    #[cfg(not(windows))]
    let (shell_bin, shell_flag, failing_script, ignored_script) = (
        "sh",
        "-c",
        "echo failing-output; exit 42",
        "echo ignored-output; exit 42",
    );

    let failing = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "-o",
            svg_path.to_str().expect("utf-8 svg path"),
            "--",
            shell_bin,
            shell_flag,
            failing_script,
        ])
        .output()
        .expect("run snaptty binary");

    assert_eq!(failing.status.code(), Some(42));
    assert!(
        failing.stdout.is_empty(),
        "expected quiet stdout on capture, got {:?}",
        String::from_utf8_lossy(&failing.stdout)
    );
    assert!(
        failing.stderr.is_empty(),
        "expected empty stderr on child exit propagation, got {:?}",
        String::from_utf8_lossy(&failing.stderr)
    );
    let svg_content = std::fs::read_to_string(&svg_path).expect("failing svg should be written");
    assert!(
        svg_content.contains("failing-output"),
        "expected failing output in SVG, got {svg_content}"
    );

    let ignored = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "-o",
            png_path.to_str().expect("utf-8 png path"),
            "--ignore-exit-code",
            "--",
            shell_bin,
            shell_flag,
            ignored_script,
        ])
        .output()
        .expect("run snaptty binary with --ignore-exit-code");

    assert_eq!(ignored.status.code(), Some(0));
    assert_eq!(ignored.stdout, b"");
    let png_bytes = std::fs::read(&png_path).expect("ignored png should be written");
    assert!(png_bytes.len() > 24);
    assert_eq!(&png_bytes[..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn cli_binary_fails_nonzero_with_empty_stdout_on_timeout_even_when_ignoring_exit_code() {
    #[cfg(windows)]
    let (shell_bin, shell_flag, timeout_script) =
        ("cmd", "/C", "echo partial & ping -n 6 127.0.0.1 >nul");
    #[cfg(not(windows))]
    let (shell_bin, shell_flag, timeout_script) = ("sh", "-c", "echo partial; sleep 5");

    let output = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "-o",
            "out.png",
            "--timeout",
            "200ms",
            "--ignore-exit-code",
            "--",
            shell_bin,
            shell_flag,
            timeout_script,
        ])
        .output()
        .expect("run snaptty binary with timeout");

    assert_ne!(output.status.code(), Some(0));
    assert!(
        output.stdout.is_empty(),
        "timeout must not emit partial output, got {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("timed out"),
        "expected timeout error on stderr, got {:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cli_binary_rejects_multiple_tokens_with_shell_flag() {
    let output = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "-o",
            "out.png",
            "--shell",
            "--",
            "grep",
            "one two three",
            "file.txt",
        ])
        .output()
        .expect("run snaptty binary with multi-token --shell");

    assert_ne!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("Option --shell expects a single command string"),
        "unexpected stderr: {:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn cli_binary_times_out_when_piped_stdin_stalls() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let out_path = temp_dir.path().join("stalled.png");
    let started = Instant::now();

    let mut child = Command::new(snaptty_bin())
        .args([
            "--no-config",
            "-o",
            out_path.to_str().expect("utf-8 path"),
            "--timeout",
            "200ms",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn snaptty with open stdin pipe");

    // Hold stdin open until after snaptty exits on timeout.
    let held_stdin = child.stdin.take();
    let output = child.wait_with_output().expect("wait for snaptty timeout");
    drop(held_stdin);

    assert!(
        started.elapsed() < Duration::from_secs(2),
        "stdin timeout took too long: {:?}",
        started.elapsed()
    );
    assert_ne!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("timed out"),
        "expected timeout error on stderr, got {:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!out_path.exists());
}

#[test]
fn cli_binary_rejects_command_only_flags_in_piped_stdin_mode() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let out_path = temp_dir.path().join("rejected.png");

    for flag in ["--prompt", "--shell", "--ignore-exit-code"] {
        let mut child = Command::new(snaptty_bin())
            .args([
                "--no-config",
                "-o",
                out_path.to_str().expect("utf-8 path"),
                flag,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn snaptty with rejected stdin flag");

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"hello\n");
        }

        let output = child.wait_with_output().expect("wait for snaptty");
        assert_ne!(
            output.status.code(),
            Some(0),
            "expected {flag} to fail in stdin mode"
        );
        assert_eq!(output.stdout, b"");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("cannot be used when reading piped input from stdin"),
            "unexpected stderr for {flag}: {stderr:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn cli_binary_rejects_missing_command_when_stdin_is_a_terminal() {
    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let out_path = temp_dir.path().join("tty.png");

    let config = RunnerConfig {
        command: CommandInvocation::Direct {
            program: String::from(snaptty_bin()),
            arguments: vec![
                String::from("--no-config"),
                String::from("-o"),
                out_path.to_str().expect("utf-8 path").to_owned(),
            ],
        },
        dimensions: default_dimensions(),
        timeout: TimeoutSetting::Limited(Duration::from_secs(5)),
        max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
        terminal_colors: None,
    };

    let capture = execute(&config).expect("run snaptty inside PTY");
    assert!(!capture.exit_status.is_success());
    let output_text = String::from_utf8_lossy(&capture.bytes);
    assert!(
        output_text.contains("A target command or piped stdin input is required"),
        "expected missing command/stdin error on TTY, got {output_text:?}"
    );
    assert!(!out_path.exists());
}
