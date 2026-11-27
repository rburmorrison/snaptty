/// Command-line interface parsing and validation.
pub mod cli;

use cli::Action;

/// Runs the `snaptty` CLI entrypoint.
///
/// # Errors
///
/// Returns an error if the requested CLI action is not yet implemented or fails during execution.
pub fn run() -> anyhow::Result<()> {
    let action = cli::parse();

    let unimplemented_feature = match action {
        Action::Capture(_) => "Screenshot capture",
        Action::ListThemes => "Theme listing",
        Action::ListWindowThemes => "Window theme listing",
    };

    anyhow::bail!("{unimplemented_feature} is not implemented yet")
}
