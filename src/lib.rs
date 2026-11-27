/// Command-line interface parsing and validation.
pub mod cli;
/// Configuration file loading, bootstrapping, and precedence merging.
pub mod config;

use cli::Action;

/// Runs the `snaptty` CLI entrypoint.
///
/// # Errors
///
/// Returns an error if configuration loading fails or if the requested CLI action is not yet
/// implemented.
pub fn run() -> anyhow::Result<()> {
    let action = cli::parse();

    match action {
        Action::Capture(options) => {
            let file_config = config::load_config(&options.config_source)?;
            let _resolved = config::resolve_config(*options, file_config);

            anyhow::bail!("Screenshot capture is not implemented yet")
        }
        Action::ListThemes => anyhow::bail!("Theme listing is not implemented yet"),
        Action::ListWindowThemes => anyhow::bail!("Window theme listing is not implemented yet"),
    }
}
