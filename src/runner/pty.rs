use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use portable_pty::{
    ChildKiller, CommandBuilder, ExitStatus, MasterPty, PtySize, native_pty_system,
};

use super::query::{TerminalQueryColors, TerminalQueryResponder};
use super::types::{ChildExitStatus, PreparedCommand, PtyDimensions, RawCapture};
use crate::cli::TimeoutSetting;

const READER_BUFFER_SIZE: usize = 8192;
const ABORT_READER_GRACE_PERIOD: Duration = Duration::from_millis(200);

enum ReaderOutcome {
    Completed(Vec<u8>),
    LimitExceeded { limit_bytes: usize },
    IoError(io::Error),
}

enum RunnerEvent {
    ChildExited(io::Result<ExitStatus>),
    ReaderFinished(ReaderOutcome),
}

struct ProcessHandles {
    killer: Box<dyn ChildKiller + Send + Sync>,
    #[cfg(unix)]
    child_pid: Option<u32>,
    #[cfg(unix)]
    pgrp_leader: Option<libc::pid_t>,
}

pub(super) fn execute_prepared(
    command: &PreparedCommand,
    dimensions: PtyDimensions,
    timeout: TimeoutSetting,
    max_capture_bytes: usize,
    terminal_colors: Option<TerminalQueryColors>,
) -> anyhow::Result<RawCapture> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: dimensions.rows,
            cols: dimensions.columns,
            pixel_width: 0,
            pixel_height: 0,
        })
        .context("Failed to allocate pseudo-terminal")?;

    #[cfg(unix)]
    let eof_byte = configure_unix_no_echo(&*pair.master);

    let builder = build_pty_command(command);
    let child = pair.slave.spawn_command(builder).with_context(|| {
        format!(
            "Failed to spawn command `{}`",
            command.program.to_string_lossy()
        )
    })?;

    // Drop the slave handle immediately so the master reader observes EOF/EIO when the child exits.
    drop(pair.slave);

    let reader = pair
        .master
        .try_clone_reader()
        .context("Failed to open PTY output reader")?;
    let writer = pair
        .master
        .take_writer()
        .context("Failed to open PTY input writer")?;

    #[cfg(unix)]
    let writer = send_unix_eof(writer, eof_byte);

    let mut handles = ProcessHandles {
        killer: child.clone_killer(),
        #[cfg(unix)]
        child_pid: child.process_id(),
        #[cfg(unix)]
        pgrp_leader: pair.master.process_group_leader(),
    };

    let (tx, rx) = mpsc::channel();
    let reader_handle = spawn_reader_thread(
        reader,
        writer,
        max_capture_bytes,
        terminal_colors,
        tx.clone(),
    );
    let waiter_handle = spawn_waiter_thread(child, tx);

    let (child_result, reader_outcome) = wait_for_completion(
        &rx,
        pair.master,
        &mut handles,
        waiter_handle,
        reader_handle,
        timeout,
    )?;

    build_capture_result(child_result, reader_outcome)
}

fn build_pty_command(command: &PreparedCommand) -> CommandBuilder {
    let mut builder = CommandBuilder::new(&command.program);
    builder.args(&command.arguments);

    if let Ok(working_directory) = std::env::current_dir() {
        builder.cwd(working_directory);
    }

    for variable in &command.environment {
        builder.env(&variable.name, &variable.value);
    }

    builder
}

#[cfg(unix)]
fn configure_unix_no_echo(master: &dyn MasterPty) -> u8 {
    const FALLBACK_EOF_BYTE: u8 = 0x04;

    let Some(raw_fd) = master.as_raw_fd() else {
        return FALLBACK_EOF_BYTE;
    };

    let mut termios = std::mem::MaybeUninit::<libc::termios>::uninit();

    // SAFETY: `raw_fd` is a valid open PTY master file descriptor borrowed from `master` for the
    // duration of this call, and `termios` is valid writable storage initialized by `tcgetattr`.
    let read_status = unsafe { libc::tcgetattr(raw_fd, termios.as_mut_ptr()) };
    if read_status != 0 {
        return FALLBACK_EOF_BYTE;
    }

    // SAFETY: `tcgetattr` succeeded above and fully initialized `termios`.
    let mut termios = unsafe { termios.assume_init() };
    termios.c_lflag &= !(libc::ECHO | libc::ECHONL);

    // SAFETY: `raw_fd` remains a valid open PTY master fd and `termios` is initialized.
    let _ = unsafe { libc::tcsetattr(raw_fd, libc::TCSANOW, &raw const termios) };

    let eof_byte = termios.c_cc[libc::VEOF];
    if eof_byte == 0 {
        FALLBACK_EOF_BYTE
    } else {
        eof_byte
    }
}

#[cfg(unix)]
fn send_unix_eof(mut writer: Box<dyn Write + Send>, eof_byte: u8) -> Box<dyn Write + Send> {
    if writer.write_all(&[eof_byte]).is_ok() {
        let _ = writer.flush();
    }

    writer
}

fn spawn_reader_thread(
    mut reader: Box<dyn Read + Send>,
    mut writer: Box<dyn Write + Send>,
    max_capture_bytes: usize,
    terminal_colors: Option<TerminalQueryColors>,
    sender: mpsc::Sender<RunnerEvent>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let outcome = read_pty_output(
            &mut *reader,
            &mut *writer,
            max_capture_bytes,
            terminal_colors,
        );
        drop(reader);
        drop(writer);
        let _ = sender.send(RunnerEvent::ReaderFinished(outcome));
    })
}

fn read_pty_output(
    reader: &mut dyn Read,
    writer: &mut dyn Write,
    max_capture_bytes: usize,
    terminal_colors: Option<TerminalQueryColors>,
) -> ReaderOutcome {
    let mut captured = Vec::new();
    let mut buffer = [0_u8; READER_BUFFER_SIZE];
    let mut responder = TerminalQueryResponder::new(terminal_colors);

    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return ReaderOutcome::Completed(captured),
            Ok(bytes_read) => {
                if captured.len().saturating_add(bytes_read) > max_capture_bytes {
                    return ReaderOutcome::LimitExceeded {
                        limit_bytes: max_capture_bytes,
                    };
                }

                if let Some(chunk) = buffer.get(..bytes_read) {
                    captured.extend_from_slice(chunk);

                    let reply = responder.feed(chunk);
                    if !reply.is_empty() && writer.write_all(&reply).is_ok() {
                        let _ = writer.flush();
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if is_pty_eof_error(&error) => return ReaderOutcome::Completed(captured),
            Err(error) => return ReaderOutcome::IoError(error),
        }
    }
}

#[cfg(unix)]
fn is_pty_eof_error(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::EIO)
}

#[cfg(not(unix))]
const fn is_pty_eof_error(_error: &io::Error) -> bool {
    false
}

fn spawn_waiter_thread(
    mut child: Box<dyn portable_pty::Child + Send + Sync>,
    sender: mpsc::Sender<RunnerEvent>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let status = child.wait();
        let _ = sender.send(RunnerEvent::ChildExited(status));
    })
}

fn wait_for_completion(
    rx: &Receiver<RunnerEvent>,
    master: Box<dyn MasterPty + Send>,
    handles: &mut ProcessHandles,
    waiter_handle: JoinHandle<()>,
    reader_handle: JoinHandle<()>,
    timeout: TimeoutSetting,
) -> anyhow::Result<(io::Result<ExitStatus>, ReaderOutcome)> {
    let deadline = match timeout {
        TimeoutSetting::Disabled => None,
        TimeoutSetting::Limited(duration) => Instant::now().checked_add(duration),
    };

    let mut master = Some(master);
    let mut child_result: Option<io::Result<ExitStatus>> = None;
    let mut reader_outcome: Option<ReaderOutcome> = None;

    while child_result.is_none() || reader_outcome.is_none() {
        let event = match receive_next_event(rx, deadline) {
            Ok(event) => event,
            Err(WaitError::TimedOut) => {
                terminate_process_tree(handles, child_result.is_none());
                drop(master.take());
                reap_after_abort(
                    rx,
                    waiter_handle,
                    reader_handle,
                    child_result.is_some(),
                    reader_outcome.is_some(),
                );

                return Err(timeout_error(timeout));
            }
            Err(WaitError::Disconnected) => {
                anyhow::bail!("Internal PTY runner worker terminated unexpectedly");
            }
        };

        match event {
            RunnerEvent::ChildExited(result) => {
                child_result = Some(result);
                #[cfg(windows)]
                {
                    // Windows ConPTY keeps the output pipe open until `ClosePseudoConsole`
                    // runs on master drop; drop here while the reader drains so it sees EOF.
                    drop(master.take());
                }
            }
            RunnerEvent::ReaderFinished(ReaderOutcome::LimitExceeded { limit_bytes }) => {
                terminate_process_tree(handles, child_result.is_none());
                drop(master.take());
                reap_after_abort(
                    rx,
                    waiter_handle,
                    reader_handle,
                    child_result.is_some(),
                    true,
                );

                anyhow::bail!(
                    "Command output exceeded the maximum capture limit of {limit_bytes} bytes"
                );
            }
            RunnerEvent::ReaderFinished(outcome) => {
                reader_outcome = Some(outcome);
            }
        }
    }

    drop(master);
    join_worker(waiter_handle, "waiter")?;
    join_worker(reader_handle, "reader")?;

    let status = child_result.context("Missing child exit status from PTY waiter")?;
    let outcome = reader_outcome.context("Missing output outcome from PTY reader")?;

    Ok((status, outcome))
}

enum WaitError {
    TimedOut,
    Disconnected,
}

fn receive_next_event(
    rx: &Receiver<RunnerEvent>,
    deadline: Option<Instant>,
) -> Result<RunnerEvent, WaitError> {
    let Some(limit) = deadline else {
        return rx.recv().map_err(|_| WaitError::Disconnected);
    };

    let Some(remaining) = limit.checked_duration_since(Instant::now()) else {
        return Err(WaitError::TimedOut);
    };

    rx.recv_timeout(remaining).map_err(|error| match error {
        RecvTimeoutError::Timeout => WaitError::TimedOut,
        RecvTimeoutError::Disconnected => WaitError::Disconnected,
    })
}

fn timeout_error(timeout: TimeoutSetting) -> anyhow::Error {
    match timeout {
        TimeoutSetting::Limited(duration) => {
            anyhow::anyhow!(
                "Command timed out after {}",
                humantime::format_duration(duration)
            )
        }
        TimeoutSetting::Disabled => anyhow::anyhow!("Command timed out"),
    }
}

fn terminate_process_tree(handles: &mut ProcessHandles, child_still_running: bool) {
    #[cfg(unix)]
    {
        if let Some(pgid) = handles.pgrp_leader {
            send_sigkill_to_group(pgid);
        }

        if child_still_running
            && let Some(pid) = handles.child_pid
            && let Ok(pgid) = libc::pid_t::try_from(pid)
            && handles.pgrp_leader != Some(pgid)
        {
            send_sigkill_to_group(pgid);
        }
    }

    if child_still_running {
        let _ = handles.killer.kill();
    }
}

#[cfg(unix)]
fn send_sigkill_to_group(pgid: libc::pid_t) {
    if pgid > 0 {
        // SAFETY: `pgid > 0` targets a specific process group rather than `0` (own group) or `-1`.
        let _ = unsafe { libc::killpg(pgid, libc::SIGKILL) };
    }
}

fn reap_after_abort(
    rx: &Receiver<RunnerEvent>,
    waiter_handle: JoinHandle<()>,
    reader_handle: JoinHandle<()>,
    mut child_done: bool,
    mut reader_done: bool,
) {
    let grace_deadline = Instant::now() + ABORT_READER_GRACE_PERIOD;

    while !child_done || !reader_done {
        let Some(remaining) = grace_deadline.checked_duration_since(Instant::now()) else {
            break;
        };

        match rx.recv_timeout(remaining) {
            Ok(RunnerEvent::ChildExited(_)) => child_done = true,
            Ok(RunnerEvent::ReaderFinished(_)) => reader_done = true,
            Err(_) => break,
        }
    }

    let _ = waiter_handle.join();

    if reader_done {
        let _ = reader_handle.join();
    }
}

fn join_worker(handle: JoinHandle<()>, role: &str) -> anyhow::Result<()> {
    handle
        .join()
        .map_err(|_| anyhow::anyhow!("Internal PTY {role} thread panicked"))
}

fn build_capture_result(
    child_result: io::Result<ExitStatus>,
    reader_outcome: ReaderOutcome,
) -> anyhow::Result<RawCapture> {
    let status = child_result.context("Failed while waiting for child process")?;

    let bytes = match reader_outcome {
        ReaderOutcome::Completed(bytes) => bytes,
        ReaderOutcome::IoError(error) => {
            return Err(anyhow::Error::new(error).context("Failed to read PTY output"));
        }
        ReaderOutcome::LimitExceeded { limit_bytes } => {
            anyhow::bail!(
                "Command output exceeded the maximum capture limit of {limit_bytes} bytes"
            );
        }
    };

    Ok(RawCapture {
        bytes,
        exit_status: ChildExitStatus {
            exit_code: status.exit_code(),
            signal: status.signal().map(str::to_owned),
        },
    })
}
