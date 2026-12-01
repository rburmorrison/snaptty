use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Context as _;

use super::encoding::{
    encode_png_base64, encode_powershell_encoded_command, wsl_powershell_script,
};
use super::types::LinuxClipboardTool;
use crate::cli::TimeoutSetting;

const MAX_STDERR_CAPTURE_BYTES: u64 = 64 * 1024;
const WAIT_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Pipes PNG bytes to `wl-copy` or `xclip` with null-redirected stdout/stderr so daemonized
/// background selection holders cannot keep pipes open and hang `snaptty`.
///
/// # Errors
///
/// Returns an error if spawning fails, the tool times out, the tool exits with a non-zero status,
/// or writing PNG bytes to `stdin` fails (including premature `BrokenPipe` on exit `0`).
pub fn copy_via_linux_tool(
    tool: &LinuxClipboardTool,
    png_bytes: &[u8],
    timeout: TimeoutSetting,
) -> anyhow::Result<()> {
    let (executable, args, label): (&Path, &[&str], &str) = match tool {
        LinuxClipboardTool::WlCopy { executable } => {
            (executable.as_path(), &["--type", "image/png"], "wl-copy")
        }
        LinuxClipboardTool::Xclip { executable } => (
            executable.as_path(),
            &["-selection", "clipboard", "-t", "image/png"],
            "xclip",
        ),
    };

    let mut child = Command::new(executable)
        .args(args)
        .stdin(Stdio::piped())
        // Null-redirect stdout/stderr so forked selection daemons do not hold pipes open.
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Failed to spawn {label} (`{}`)", executable.display()))?;

    // Write stdin on a helper thread so payloads >64 KiB cannot block before `wait_with_timeout`.
    let stdin_writer = spawn_stdin_writer(child.stdin.take(), png_bytes.to_vec());
    let status = wait_with_timeout(&mut child, timeout, label)?;

    if !status.success() {
        join_stdin_writer(stdin_writer);
        anyhow::bail!("{label} exited with status {status}");
    }

    join_stdin_writer_checked(stdin_writer)
        .with_context(|| format!("Failed to write PNG data to {label} stdin"))?;
    Ok(())
}

/// Bridges PNG bytes from WSL to the Windows host clipboard by piping Base64 to `powershell.exe`.
///
/// # Errors
///
/// Returns an error if spawning PowerShell fails, PowerShell times out, PowerShell exits with a
/// non-zero status, or writing Base64 PNG bytes to `stdin` fails.
pub fn copy_via_wsl_powershell(
    executable: &Path,
    png_bytes: &[u8],
    timeout: TimeoutSetting,
) -> anyhow::Result<()> {
    let mut payload = encode_png_base64(png_bytes).into_bytes();
    // Trailing newline ensures PowerShell's line-based `$input` pipeline enumerator terminates cleanly.
    payload.push(b'\n');
    let encoded_command = encode_powershell_encoded_command(wsl_powershell_script());

    let mut child = Command::new(executable)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-EncodedCommand",
            encoded_command.as_str(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| {
            format!(
                "Failed to spawn WSL clipboard bridge (`{}`)",
                executable.display()
            )
        })?;

    let stderr_reader = child.stderr.take().map(|stderr| {
        thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stderr
                .take(MAX_STDERR_CAPTURE_BYTES)
                .read_to_end(&mut buffer);
            String::from_utf8_lossy(&buffer).trim().to_owned()
        })
    });
    let stdin_writer = spawn_stdin_writer(child.stdin.take(), payload);

    // Check timeout before joining helper threads so leaked descendant descriptors cannot hang exit.
    let status = wait_with_timeout(&mut child, timeout, "WSL PowerShell clipboard bridge")?;
    let stderr_text = stderr_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();

    if !status.success() {
        join_stdin_writer(stdin_writer);
        if stderr_text.is_empty() {
            anyhow::bail!("WSL PowerShell clipboard bridge exited with status {status}");
        }
        anyhow::bail!("WSL PowerShell clipboard bridge exited with status {status}: {stderr_text}");
    }

    join_stdin_writer_checked(stdin_writer)
        .context("Failed to write Base64 PNG payload to WSL PowerShell stdin")?;
    Ok(())
}

fn spawn_stdin_writer(
    stdin: Option<ChildStdin>,
    bytes: Vec<u8>,
) -> Option<JoinHandle<io::Result<()>>> {
    let mut pipe = stdin?;
    Some(thread::spawn(move || {
        pipe.write_all(&bytes)?;
        pipe.flush()
    }))
}

fn join_stdin_writer(writer: Option<JoinHandle<io::Result<()>>>) {
    if let Some(handle) = writer {
        let _ = handle.join();
    }
}

fn join_stdin_writer_checked(writer: Option<JoinHandle<io::Result<()>>>) -> io::Result<()> {
    let Some(handle) = writer else {
        return Ok(());
    };

    handle
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("stdin writer thread panicked")))
}

fn wait_with_timeout(
    child: &mut Child,
    timeout: TimeoutSetting,
    label: &str,
) -> anyhow::Result<ExitStatus> {
    let deadline = match timeout {
        TimeoutSetting::Disabled => {
            return child
                .wait()
                .with_context(|| format!("Failed while waiting for {label}"));
        }
        TimeoutSetting::Limited(duration) => match Instant::now().checked_add(duration) {
            Some(deadline) => (deadline, duration),
            None => {
                return child
                    .wait()
                    .with_context(|| format!("Failed while waiting for {label}"));
            }
        },
    };
    let (deadline, duration) = deadline;

    loop {
        if let Some(status) = child
            .try_wait()
            .with_context(|| format!("Failed while waiting for {label}"))?
        {
            return Ok(status);
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("{label} timed out after {duration:?}");
        }

        thread::sleep(remaining.min(WAIT_POLL_INTERVAL));
    }
}
