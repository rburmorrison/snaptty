use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use anyhow::Context as _;

use super::types::FileConfig;
use super::{DEFAULT_CONFIG_TEMPLATE, parse_config_toml};
use crate::cli::ConfigSource;

pub struct LoadedConfig {
    pub config: FileConfig,
    pub warning: Option<String>,
}

/// Resolves the platform default `snaptty` configuration directory, if available.
#[must_use]
pub fn default_config_dir() -> Option<PathBuf> {
    let xdg_config_home = std::env::var_os("XDG_CONFIG_HOME");
    let platform_config_dir =
        directories::BaseDirs::new().map(|dirs| dirs.config_dir().to_path_buf());

    default_config_dir_from(xdg_config_home.as_deref(), platform_config_dir.as_deref())
}

/// Resolves the platform default `config.toml` path, if a user config directory exists.
#[must_use]
pub fn default_config_path() -> Option<PathBuf> {
    default_config_dir().map(|dir| dir.join("config.toml"))
}

fn default_config_dir_from(
    xdg_config_home: Option<&OsStr>,
    platform_config_dir: Option<&Path>,
) -> Option<PathBuf> {
    #[cfg(unix)]
    if let Some(raw_xdg) = xdg_config_home
        && !raw_xdg.is_empty()
    {
        let xdg_path = Path::new(raw_xdg);
        if xdg_path.is_absolute() {
            return Some(xdg_path.join("snaptty"));
        }
    }

    #[cfg(not(unix))]
    let _ = xdg_config_home;

    platform_config_dir.map(|dir| dir.join("snaptty"))
}

#[cfg(test)]
fn default_config_path_from(
    xdg_config_home: Option<&OsStr>,
    platform_config_dir: Option<&Path>,
) -> Option<PathBuf> {
    default_config_dir_from(xdg_config_home, platform_config_dir).map(|dir| dir.join("config.toml"))
}

/// Loads `config.toml` according to `source`, creating a commented default file on first run.
///
/// # Errors
///
/// Returns an error if an explicit `--config` path cannot be read or if an existing `config.toml`
/// contains invalid TOML or unsupported fields/values. First-run creation failures on the default
/// config path emit a warning to `stderr` and fall back to built-in defaults.
pub fn load_config(source: &ConfigSource) -> anyhow::Result<FileConfig> {
    let default_path = matches!(source, ConfigSource::Default)
        .then(default_config_path)
        .flatten();
    let loaded = load_config_from(source, default_path.as_deref())?;

    if let Some(warning) = loaded.warning {
        eprintln!("warning: {warning}");
    }

    Ok(loaded.config)
}

pub fn load_config_from(
    source: &ConfigSource,
    default_path: Option<&Path>,
) -> anyhow::Result<LoadedConfig> {
    match source {
        ConfigSource::Disabled => Ok(LoadedConfig {
            config: FileConfig::default(),
            warning: None,
        }),
        ConfigSource::File(path) => {
            let config = read_and_parse_config(path)?;
            Ok(LoadedConfig {
                config,
                warning: None,
            })
        }
        ConfigSource::Default => load_default_config(default_path),
    }
}

fn load_default_config(default_path: Option<&Path>) -> anyhow::Result<LoadedConfig> {
    let Some(path) = default_path else {
        return Ok(LoadedConfig {
            config: FileConfig::default(),
            warning: Some(String::from(
                "Could not determine configuration directory; using built-in defaults",
            )),
        });
    };

    match fs::read_to_string(path) {
        Ok(contents) => {
            let config = parse_config_toml(&contents)
                .with_context(|| format!("Invalid configuration in `{}`", path.display()))?;
            Ok(LoadedConfig {
                config,
                warning: None,
            })
        }
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            bootstrap_default_config(path)
        }
        Err(error) => Err(anyhow::Error::new(error).context(format!(
            "Failed to read configuration file `{}`",
            path.display()
        ))),
    }
}

fn bootstrap_default_config(path: &Path) -> anyhow::Result<LoadedConfig> {
    if let Some(parent) = path.parent()
        && let Err(error) = fs::create_dir_all(parent)
    {
        return Ok(LoadedConfig {
            config: FileConfig::default(),
            warning: Some(format!(
                "Could not create configuration directory `{}`: {error}",
                parent.display()
            )),
        });
    }

    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            if let Err(error) = file.write_all(DEFAULT_CONFIG_TEMPLATE.as_bytes()) {
                return Ok(LoadedConfig {
                    config: FileConfig::default(),
                    warning: Some(format!(
                        "Could not write default configuration file `{}`: {error}",
                        path.display()
                    )),
                });
            }

            Ok(LoadedConfig {
                config: FileConfig::default(),
                warning: None,
            })
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let config = read_and_parse_config(path)?;
            Ok(LoadedConfig {
                config,
                warning: None,
            })
        }
        Err(error) => Ok(LoadedConfig {
            config: FileConfig::default(),
            warning: Some(format!(
                "Could not create default configuration file `{}`: {error}",
                path.display()
            )),
        }),
    }
}

fn read_and_parse_config(path: &Path) -> anyhow::Result<FileConfig> {
    let contents = fs::read_to_string(path)
        .with_context(|| format!("Failed to read configuration file `{}`", path.display()))?;

    parse_config_toml(&contents)
        .with_context(|| format!("Invalid configuration in `{}`", path.display()))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn default_config_path_prefers_absolute_xdg_config_home_on_unix() {
        let fallback = Path::new("/fallback/config");

        #[cfg(unix)]
        {
            assert_eq!(
                default_config_path_from(Some(OsStr::new("/custom/xdg")), Some(fallback)),
                Some(PathBuf::from("/custom/xdg/snaptty/config.toml"))
            );
            assert_eq!(
                default_config_path_from(Some(OsStr::new("")), Some(fallback)),
                Some(PathBuf::from("/fallback/config/snaptty/config.toml"))
            );
            assert_eq!(
                default_config_path_from(Some(OsStr::new("relative/xdg")), Some(fallback)),
                Some(PathBuf::from("/fallback/config/snaptty/config.toml"))
            );
        }

        assert_eq!(
            default_config_path_from(None, Some(fallback)),
            Some(PathBuf::from("/fallback/config/snaptty/config.toml"))
        );
        assert_eq!(default_config_path_from(None, None), None);
    }

    #[test]
    fn default_source_creates_template_on_first_run_and_loads_subsequent_edits() {
        let temp_dir = TempDir::new().expect("temp dir");
        let config_path = temp_dir.path().join("snaptty").join("config.toml");

        let first_run = load_config_from(&ConfigSource::Default, Some(&config_path))
            .expect("first-run bootstrap");
        assert_eq!(first_run.config, FileConfig::default());
        assert_eq!(first_run.warning, None);

        let written = fs::read_to_string(&config_path).expect("written template");
        assert_eq!(written, DEFAULT_CONFIG_TEMPLATE);

        fs::write(&config_path, "max_rows = 25\nprompt = \"> \"\n").expect("write custom config");
        let second_run =
            load_config_from(&ConfigSource::Default, Some(&config_path)).expect("load existing");
        assert_eq!(second_run.warning, None);
        assert_eq!(second_run.config.max_rows, NonZeroU16::new(25));
        assert_eq!(second_run.config.prompt.as_deref(), Some("> "));
    }

    #[test]
    fn disabled_source_skips_reading_and_creation() {
        let temp_dir = TempDir::new().expect("temp dir");
        let config_path = temp_dir.path().join("snaptty").join("config.toml");

        let loaded =
            load_config_from(&ConfigSource::Disabled, Some(&config_path)).expect("disabled config");
        assert_eq!(loaded.config, FileConfig::default());
        assert_eq!(loaded.warning, None);
        assert!(!config_path.exists());
    }

    #[test]
    fn explicit_file_source_reads_existing_and_errors_when_missing_without_creating() {
        let temp_dir = TempDir::new().expect("temp dir");
        let missing_path = temp_dir.path().join("missing.toml");

        let missing_error = load_config_from(&ConfigSource::File(missing_path.clone()), None)
            .err()
            .expect("missing file should fail");
        assert!(
            missing_error
                .to_string()
                .contains("Failed to read configuration file")
        );
        assert!(!missing_path.exists());

        let valid_path = temp_dir.path().join("custom.toml");
        fs::write(&valid_path, "theme = \"nord\"\n").expect("write explicit config");
        let loaded =
            load_config_from(&ConfigSource::File(valid_path), None).expect("load explicit");
        assert_eq!(loaded.config.theme.as_deref(), Some("nord"));
        assert_eq!(loaded.warning, None);
    }

    #[test]
    fn invalid_existing_default_config_returns_error() {
        let temp_dir = TempDir::new().expect("temp dir");
        let config_path = temp_dir.path().join("snaptty").join("config.toml");
        fs::create_dir_all(config_path.parent().expect("parent")).expect("create parent");
        fs::write(&config_path, "rows = 24\n").expect("write invalid config");

        let error = load_config_from(&ConfigSource::Default, Some(&config_path))
            .err()
            .expect("invalid default config should error");
        assert!(error.to_string().contains("Invalid configuration in"));
    }

    #[test]
    fn unwritable_default_config_location_warns_and_uses_defaults() {
        let temp_dir = TempDir::new().expect("temp dir");
        // Place a regular file where the parent directory would be created so create_dir_all fails
        // reliably across platforms and user privileges.
        let blocking_file = temp_dir.path().join("not_a_dir");
        fs::write(&blocking_file, "blocker").expect("write blocker file");
        let blocked_config_path = blocking_file.join("snaptty").join("config.toml");

        let loaded = load_config_from(&ConfigSource::Default, Some(&blocked_config_path))
            .expect("unwritable default location should not fail capture");
        assert_eq!(loaded.config, FileConfig::default());
        assert!(
            loaded
                .warning
                .as_deref()
                .is_some_and(|message| !message.is_empty())
        );
    }
}
