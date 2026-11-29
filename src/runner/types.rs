use std::ffi::OsString;

use super::query::TerminalQueryColors;
use crate::cli::{CommandInvocation, TimeoutSetting};
use crate::config::SizingConfig;

/// Default upper bound on captured PTY bytes (`16 MiB`) to prevent runaway output from exhausting memory.
pub const DEFAULT_MAX_CAPTURE_BYTES: usize = 16 * 1024 * 1024;

/// Pseudo-terminal viewport dimensions in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtyDimensions {
    /// Terminal row count.
    pub rows: u16,
    /// Terminal column count.
    pub columns: u16,
}

impl From<&SizingConfig> for PtyDimensions {
    fn from(sizing: &SizingConfig) -> Self {
        Self {
            rows: sizing.rows.get(),
            columns: sizing.columns.get(),
        }
    }
}

/// Target operating system family used for shell command resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetPlatform {
    /// POSIX / Unix-like operating system.
    Unix,
    /// Microsoft Windows operating system.
    Windows,
}

impl TargetPlatform {
    /// Returns the compile-time target platform family.
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(windows)]
        {
            Self::Windows
        }

        #[cfg(not(windows))]
        {
            Self::Unix
        }
    }
}

/// Environment variable assignment applied to the spawned child command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentVariable {
    /// Environment variable key.
    pub name: OsString,
    /// Environment variable value.
    pub value: OsString,
}

/// Concrete executable invocation and environment ready for PTY spawning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedCommand {
    /// Program executable name or path.
    pub program: OsString,
    /// Positional arguments passed to `program`.
    pub arguments: Vec<OsString>,
    /// Environment overrides applied to the child process.
    pub environment: Vec<EnvironmentVariable>,
}

/// Configuration for executing a command inside a pseudo-terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerConfig {
    /// Target command and invocation mode.
    pub command: CommandInvocation,
    /// Initial pseudo-terminal dimensions.
    pub dimensions: PtyDimensions,
    /// Execution timeout policy.
    pub timeout: TimeoutSetting,
    /// Maximum number of output bytes captured before aborting the child.
    pub max_capture_bytes: usize,
    /// Optional theme foreground/background colors used to answer OSC 10/11 queries.
    pub terminal_colors: Option<TerminalQueryColors>,
}

impl RunnerConfig {
    /// Creates a [`RunnerConfig`] for executing `command` with the default `16 MiB` capture limit.
    #[must_use]
    pub const fn new(
        command: CommandInvocation,
        dimensions: PtyDimensions,
        timeout: TimeoutSetting,
    ) -> Self {
        Self {
            command,
            dimensions,
            timeout,
            max_capture_bytes: DEFAULT_MAX_CAPTURE_BYTES,
            terminal_colors: None,
        }
    }

    /// Attaches theme colors so OSC 10/11 terminal queries receive matching RGB responses.
    #[must_use]
    pub const fn with_terminal_colors(mut self, colors: TerminalQueryColors) -> Self {
        self.terminal_colors = Some(colors);
        self
    }
}

/// Exit status reported by the child process inside the pseudo-terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildExitStatus {
    /// Numeric exit status code reported by the child process.
    pub exit_code: u32,
    /// Signal name if the child process terminated due to a signal.
    pub signal: Option<String>,
}

impl ChildExitStatus {
    /// Returns `true` when the child exited with code `0` and without a terminating signal.
    #[must_use]
    pub const fn is_success(&self) -> bool {
        self.exit_code == 0 && self.signal.is_none()
    }

    /// Maps the child exit status to a process exit code for `snaptty`.
    #[must_use]
    pub fn process_exit_code(&self, ignore_exit_code: bool) -> u8 {
        if ignore_exit_code || self.is_success() {
            return 0;
        }

        if let Some(signal_name) = self.signal.as_deref() {
            return signal_exit_code(signal_name);
        }

        u8::try_from(self.exit_code)
            .ok()
            .filter(|&code| code != 0)
            .unwrap_or(1)
    }
}

fn signal_exit_code(signal_name: &str) -> u8 {
    let upper = signal_name.trim().to_ascii_uppercase();
    let short_name = upper.strip_prefix("SIG").unwrap_or(&upper);

    match short_name {
        "HUP" => 129,
        "INT" => 130,
        "QUIT" => 131,
        "ILL" => 132,
        "ABRT" => 134,
        "KILL" => 137,
        "SEGV" => 139,
        "PIPE" => 141,
        "ALRM" => 142,
        "TERM" => 143,
        _ => 1,
    }
}

/// Raw byte stream and exit status captured from a pseudo-terminal execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCapture {
    /// Raw bytes emitted by the child on the pseudo-terminal.
    pub bytes: Vec<u8>,
    /// Exit status reported by the child process.
    pub exit_status: ChildExitStatus,
}
