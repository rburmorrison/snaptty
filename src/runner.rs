//! Cross-platform pseudo-terminal command execution and bounded stdin capture.

mod pty;
mod query;
mod stdin;
mod types;

use std::ffi::{OsStr, OsString};

pub use query::TerminalQueryColors;
pub use types::{
    ChildExitStatus, DEFAULT_MAX_CAPTURE_BYTES, EnvironmentVariable, PreparedCommand,
    PtyDimensions, RawCapture, RunnerConfig, TargetPlatform,
};

use crate::cli::{CommandInvocation, ShellProgram, TimeoutSetting};

/// Resolves a [`CommandInvocation`] into a concrete executable, argument vector, and environment.
#[must_use]
pub fn prepare_command(
    invocation: &CommandInvocation,
    platform: TargetPlatform,
    shell_env: Option<&OsStr>,
    comspec_env: Option<&OsStr>,
    pwsh_available: bool,
) -> PreparedCommand {
    let (program, arguments) = match invocation {
        CommandInvocation::Direct { program, arguments } => (
            OsString::from(program),
            arguments.iter().map(OsString::from).collect(),
        ),
        CommandInvocation::Shell { shell, command } => prepare_shell_invocation(
            shell,
            command,
            platform,
            shell_env,
            comspec_env,
            pwsh_available,
        ),
    };

    PreparedCommand {
        program,
        arguments,
        environment: default_pty_environment(),
    }
}

fn prepare_shell_invocation(
    shell: &ShellProgram,
    command: &str,
    platform: TargetPlatform,
    shell_env: Option<&OsStr>,
    comspec_env: Option<&OsStr>,
    pwsh_available: bool,
) -> (OsString, Vec<OsString>) {
    let shell_program =
        resolve_shell_program(shell, platform, shell_env, comspec_env, pwsh_available);
    let shell_args = shell_arguments(&shell_program, command.to_owned());

    (shell_program, shell_args)
}

fn resolve_shell_program(
    shell: &ShellProgram,
    platform: TargetPlatform,
    shell_env: Option<&OsStr>,
    comspec_env: Option<&OsStr>,
    pwsh_available: bool,
) -> OsString {
    match shell {
        ShellProgram::Custom(path) => path.as_os_str().to_os_string(),
        ShellProgram::Default => match platform {
            TargetPlatform::Unix => non_empty_os_str(shell_env)
                .map_or_else(|| OsString::from("/bin/sh"), OsStr::to_os_string),
            TargetPlatform::Windows => {
                if pwsh_available {
                    OsString::from("pwsh")
                } else {
                    non_empty_os_str(comspec_env)
                        .map_or_else(|| OsString::from("cmd.exe"), OsStr::to_os_string)
                }
            }
        },
    }
}

fn non_empty_os_str(value: Option<&OsStr>) -> Option<&OsStr> {
    let raw = value?;
    if raw.is_empty() {
        return None;
    }

    if let Some(text) = raw.to_str()
        && text.trim().is_empty()
    {
        return None;
    }

    Some(raw)
}

fn shell_arguments(shell_program: &OsStr, script: String) -> Vec<OsString> {
    let basename = executable_basename(shell_program);

    if basename.eq_ignore_ascii_case("cmd") || basename.eq_ignore_ascii_case("cmd.exe") {
        vec![OsString::from("/C"), OsString::from(script)]
    } else if basename.eq_ignore_ascii_case("pwsh")
        || basename.eq_ignore_ascii_case("pwsh.exe")
        || basename.eq_ignore_ascii_case("powershell")
        || basename.eq_ignore_ascii_case("powershell.exe")
    {
        vec![
            OsString::from("-NoLogo"),
            OsString::from("-Command"),
            OsString::from(script),
        ]
    } else {
        vec![OsString::from("-c"), OsString::from(script)]
    }
}

fn executable_basename(program: &OsStr) -> &str {
    program
        .to_str()
        .and_then(|text| text.rsplit(['/', '\\']).next())
        .unwrap_or_default()
}

fn default_pty_environment() -> Vec<EnvironmentVariable> {
    [
        // Advertise 256-color terminal capabilities so CLI tools emit ANSI styling.
        ("TERM", "xterm-256color"),
        // Advertise 24-bit RGB support for tools that emit truecolor escape sequences.
        ("COLORTERM", "truecolor"),
        // Bypass interactive pagers (like `less`) that open `/dev/tty` and would hang.
        ("PAGER", "cat"),
        // Override Git's pager specifically so `git log`/`git diff` stream directly to the PTY.
        ("GIT_PAGER", "cat"),
        // Fail immediately instead of blocking on interactive Git credential prompts.
        ("GIT_TERMINAL_PROMPT", "0"),
    ]
    .into_iter()
    .map(|(name, value)| EnvironmentVariable {
        name: OsString::from(name),
        value: OsString::from(value),
    })
    .collect()
}

/// Executes a command inside a pseudo-terminal and captures its raw byte stream and exit status.
///
/// # Errors
///
/// Returns an error if PTY allocation fails, the command fails to spawn, output exceeds
/// `config.max_capture_bytes`, or execution exceeds `config.timeout`.
pub fn execute(config: &RunnerConfig) -> anyhow::Result<RawCapture> {
    let shell_env = std::env::var_os("SHELL");
    let comspec_env = std::env::var_os("COMSPEC");
    let pwsh_available = is_pwsh_on_path();

    let prepared = prepare_command(
        &config.command,
        TargetPlatform::current(),
        shell_env.as_deref(),
        comspec_env.as_deref(),
        pwsh_available,
    );

    pty::execute_prepared(
        &prepared,
        config.dimensions,
        config.timeout,
        config.max_capture_bytes,
        config.terminal_colors,
    )
}

/// Reads pre-captured terminal output bytes from standard input until EOF, enforcing
/// `timeout` and `max_capture_bytes`.
///
/// On timeout, the background reader thread is detached while blocked on `io::stdin()`, which
/// keeps `std::io::Stdin` locked until `stdin` produces data/EOF or the process exits.
///
/// # Errors
///
/// Returns an error if reading stdin fails, input exceeds `max_capture_bytes`, or `timeout`
/// elapses before EOF.
pub fn capture_stdin(timeout: TimeoutSetting, max_capture_bytes: usize) -> anyhow::Result<Vec<u8>> {
    stdin::capture_stdin(timeout, max_capture_bytes)
}

#[cfg(windows)]
fn is_pwsh_on_path() -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };

    std::env::split_paths(&path_var)
        .any(|directory| directory.join("pwsh.exe").is_file() || directory.join("pwsh").is_file())
}

#[cfg(not(windows))]
const fn is_pwsh_on_path() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;
    use std::path::PathBuf;

    use super::*;
    use crate::cli::DimensionConstraint;
    use crate::config::SizingConfig;

    fn expected_env() -> Vec<EnvironmentVariable> {
        default_pty_environment()
    }

    #[test]
    fn pty_dimensions_from_sizing_extracts_fixed_and_max_bounds() {
        let sizing = SizingConfig {
            rows: DimensionConstraint::Fixed(NonZeroU16::new(24).expect("24")),
            columns: DimensionConstraint::Max(NonZeroU16::new(120).expect("120")),
        };

        assert_eq!(
            PtyDimensions::from(&sizing),
            PtyDimensions {
                rows: 24,
                columns: 120,
            }
        );
    }

    #[test]
    fn prepare_command_handles_direct_invocation() {
        let invocation = CommandInvocation::Direct {
            program: String::from("git"),
            arguments: vec![String::from("status"), String::from("--short")],
        };

        let prepared = prepare_command(&invocation, TargetPlatform::Unix, None, None, false);

        assert_eq!(prepared.program, OsString::from("git"));
        assert_eq!(
            prepared.arguments,
            vec![OsString::from("status"), OsString::from("--short")]
        );
        assert_eq!(prepared.environment, expected_env());
    }

    #[test]
    fn prepare_command_resolves_unix_default_shell() {
        let invocation = CommandInvocation::Shell {
            shell: ShellProgram::Default,
            command: String::from("echo hi | cat"),
        };

        let with_shell_env = prepare_command(
            &invocation,
            TargetPlatform::Unix,
            Some(OsStr::new("/bin/zsh")),
            None,
            false,
        );
        assert_eq!(with_shell_env.program, OsString::from("/bin/zsh"));
        assert_eq!(
            with_shell_env.arguments,
            vec![OsString::from("-c"), OsString::from("echo hi | cat")]
        );

        let fallback = prepare_command(
            &invocation,
            TargetPlatform::Unix,
            Some(OsStr::new("   ")),
            None,
            false,
        );
        assert_eq!(fallback.program, OsString::from("/bin/sh"));
        assert_eq!(
            fallback.arguments,
            vec![OsString::from("-c"), OsString::from("echo hi | cat")]
        );
    }

    #[test]
    fn prepare_command_resolves_windows_default_and_custom_shells() {
        let invocation = CommandInvocation::Shell {
            shell: ShellProgram::Default,
            command: String::from("Get-Location"),
        };

        let with_pwsh = prepare_command(
            &invocation,
            TargetPlatform::Windows,
            None,
            Some(OsStr::new("C:\\Windows\\System32\\cmd.exe")),
            true,
        );
        assert_eq!(with_pwsh.program, OsString::from("pwsh"));
        assert_eq!(
            with_pwsh.arguments,
            vec![
                OsString::from("-NoLogo"),
                OsString::from("-Command"),
                OsString::from("Get-Location"),
            ]
        );

        let with_comspec = prepare_command(
            &invocation,
            TargetPlatform::Windows,
            None,
            Some(OsStr::new("C:\\Windows\\System32\\cmd.exe")),
            false,
        );
        assert_eq!(
            with_comspec.program,
            OsString::from("C:\\Windows\\System32\\cmd.exe")
        );
        assert_eq!(
            with_comspec.arguments,
            vec![OsString::from("/C"), OsString::from("Get-Location")]
        );

        let fallback_cmd = prepare_command(&invocation, TargetPlatform::Windows, None, None, false);
        assert_eq!(fallback_cmd.program, OsString::from("cmd.exe"));
        assert_eq!(
            fallback_cmd.arguments,
            vec![OsString::from("/C"), OsString::from("Get-Location")]
        );

        let custom_powershell = CommandInvocation::Shell {
            shell: ShellProgram::Custom(PathBuf::from("powershell.exe")),
            command: String::from("Write-Host hi"),
        };
        let prepared_ps = prepare_command(
            &custom_powershell,
            TargetPlatform::Windows,
            None,
            None,
            false,
        );
        assert_eq!(prepared_ps.program, OsString::from("powershell.exe"));
        assert_eq!(
            prepared_ps.arguments,
            vec![
                OsString::from("-NoLogo"),
                OsString::from("-Command"),
                OsString::from("Write-Host hi"),
            ]
        );
    }

    #[test]
    fn child_exit_status_maps_codes_signals_and_ignore_flag() {
        let ok = ChildExitStatus {
            exit_code: 0,
            signal: None,
        };
        assert!(ok.is_success());
        assert_eq!(ok.process_exit_code(false), 0);
        assert_eq!(ok.process_exit_code(true), 0);

        let nonzero = ChildExitStatus {
            exit_code: 42,
            signal: None,
        };
        assert!(!nonzero.is_success());
        assert_eq!(nonzero.process_exit_code(false), 42);
        assert_eq!(nonzero.process_exit_code(true), 0);

        let large_windows_code = ChildExitStatus {
            exit_code: 0xC000_013A,
            signal: None,
        };
        assert_eq!(large_windows_code.process_exit_code(false), 1);

        let wrapped_256 = ChildExitStatus {
            exit_code: 256,
            signal: None,
        };
        assert_eq!(wrapped_256.process_exit_code(false), 1);

        let sigint = ChildExitStatus {
            exit_code: 1,
            signal: Some(String::from("SIGINT")),
        };
        assert!(!sigint.is_success());
        assert_eq!(sigint.process_exit_code(false), 130);
        assert_eq!(sigint.process_exit_code(true), 0);

        let sigkill = ChildExitStatus {
            exit_code: 0,
            signal: Some(String::from("SIGKILL")),
        };
        assert!(!sigkill.is_success());
        assert_eq!(sigkill.process_exit_code(false), 137);

        let sigterm = ChildExitStatus {
            exit_code: 1,
            signal: Some(String::from("SIGTERM")),
        };
        assert_eq!(sigterm.process_exit_code(false), 143);

        let unknown_signal = ChildExitStatus {
            exit_code: 0,
            signal: Some(String::from("SIGUSR99")),
        };
        assert_eq!(unknown_signal.process_exit_code(false), 1);
    }
}
