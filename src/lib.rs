/// Command-line interface parsing and validation.
pub mod cli;
/// Configuration file loading, bootstrapping, and precedence merging.
pub mod config;
/// Cross-platform pseudo-terminal command execution.
pub mod runner;

use std::io::{self, Write as _};
use std::process::ExitCode;

use anyhow::Context as _;
use cli::Action;

/// Runs the `snaptty` CLI entrypoint and returns the process exit code.
///
/// # Errors
///
/// Returns an error if configuration loading fails, command execution fails, writing output fails,
/// or the requested CLI action is not yet implemented.
pub fn run() -> anyhow::Result<ExitCode> {
    let action = cli::parse();

    match action {
        Action::Capture(options) => {
            let file_config = config::load_config(&options.config_source)?;
            let resolved = config::resolve_config(*options, file_config);
            let runner_config = runner::RunnerConfig::from(&resolved);
            let capture = runner::execute(&runner_config)?;

            write_capture_to_stdout(&capture.bytes)?;

            let exit_code = capture
                .exit_status
                .process_exit_code(resolved.execution.ignore_exit_code);
            Ok(ExitCode::from(exit_code))
        }
        Action::ListThemes => anyhow::bail!("Theme listing is not implemented yet"),
        Action::ListWindowThemes => anyhow::bail!("Window theme listing is not implemented yet"),
    }
}

fn write_capture_to_stdout(bytes: &[u8]) -> anyhow::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(bytes)
        .context("Failed to write captured command output to stdout")?;
    stdout
        .flush()
        .context("Failed to flush captured command output to stdout")?;

    Ok(())
}
