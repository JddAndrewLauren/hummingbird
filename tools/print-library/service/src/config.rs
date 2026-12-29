//! The service's configuration: where the notebook and its model files are.
//!
//! Real paths live only in the operator's own config file, never in this
//! repo (plan #924). The file is TOML:
//!
//! ```toml
//! main_clone = "/Users/someone/notebook"            # the notebook's main clone
//! checkouts = "/Users/someone/notebook-checkouts"   # holds its other checkouts
//! models = "/Users/someone/Synced/notebook-models"  # the synced model folder
//! port = 4925                                        # optional; the page's slice uses it
//! project_template = "templates/project.md"          # optional; New's template (#931)
//! inbox = "/Users/someone/Synced/notebook-inbox"     # optional; where downloads wait
//! ```
//!
//! `project_template` is repo-relative to the main clone: the notebook's own
//! project template, read when New makes a project (`crate::new_project`).
//! Without it, New refuses and says so.
//!
//! `inbox` is the folder downloaded models wait in (`crate::inbox`). Without
//! it the page shows no inbox.
//!
//! It is read from `--config <path>`, else `$PRINT_LIBRARY_CONFIG`, else
//! `~/.config/print-library/config.toml`. Every path is checked when the
//! config is loaded: a missing or unreadable one is an error naming the key
//! and the path, so a typo never turns into an empty report.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The config file, as the operator writes it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The notebook's main clone.
    pub main_clone: PathBuf,
    /// The folder whose immediate subfolders are the notebook's other checkouts.
    pub checkouts: PathBuf,
    /// The synced model folder, mirroring the notebook's relative paths.
    pub models: PathBuf,
    /// The page's loopback port. Unused by gather; read here so one file
    /// configures the whole service.
    #[serde(default)]
    pub port: Option<u16>,
    /// The notebook's project template, repo-relative to the main clone
    /// (#931). Checked when New uses it, not here.
    #[serde(default)]
    pub project_template: Option<String>,
    /// The download inbox (`crate::inbox`).
    #[serde(default)]
    pub inbox: Option<PathBuf>,
}

#[derive(Debug)]
pub enum ConfigError {
    /// The config file itself could not be read.
    File { path: PathBuf, reason: String },
    /// The config file is not valid TOML, or has a missing or unknown key.
    Parse { path: PathBuf, reason: String },
    /// A configured path does not exist or cannot be read.
    Path { key: &'static str, path: PathBuf, reason: String },
    /// Two configured paths overlap, so a copy could write inside a checkout,
    /// or a waiting download could count as kept.
    Overlap { key: &'static str, path: PathBuf, inside_key: &'static str, inside: PathBuf },
    /// No `--config`, no `$PRINT_LIBRARY_CONFIG` and no `$HOME`.
    NoLocation,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::File { path, reason } => {
                write!(f, "cannot read config file {}: {reason}", path.display())
            }
            ConfigError::Parse { path, reason } => {
                write!(f, "config file {} is not valid: {reason}", path.display())
            }
            ConfigError::Path { key, path, reason } => {
                write!(f, "config `{key}` = {}: {reason}", path.display())
            }
            ConfigError::Overlap { key, path, inside_key, inside } => write!(
                f,
                "config `{key}` = {} overlaps `{inside_key}` = {}; the synced model folder and the inbox must sit outside every checkout and each other",
                path.display(),
                inside.display()
            ),
            ConfigError::NoLocation => write!(
                f,
                "no config file: pass --config <path>, or set PRINT_LIBRARY_CONFIG, or create ~/.config/print-library/config.toml"
            ),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Where the config file is, from `--config`, the environment, then `$HOME`.
pub fn locate(flag: Option<PathBuf>) -> Result<PathBuf, ConfigError> {
    if let Some(p) = flag {
        return Ok(p);
    }
    if let Some(p) = std::env::var_os("PRINT_LIBRARY_CONFIG") {
        return Ok(PathBuf::from(p));
    }
    match std::env::var_os("HOME") {
        Some(home) => Ok(PathBuf::from(home).join(".config/print-library/config.toml")),
        None => Err(ConfigError::NoLocation),
    }
}

impl Config {
    /// Reads, parses and checks the config file at `path`.
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        let text = fs::read_to_string(path).map_err(|e| ConfigError::File {
            path: path.to_path_buf(),
            reason: e.to_string(),
        })?;
        let config: Config = toml::from_str(&text).map_err(|e| ConfigError::Parse {
            path: path.to_path_buf(),
            reason: e.message().to_string(),
        })?;
        config.check()
    }

    /// Checks that every path is a readable folder, and that the synced model
    /// folder neither sits inside a checkout nor holds one, nor the inbox any
    /// of them. Returns the config
    /// with each path made canonical.
    pub fn check(self) -> Result<Config, ConfigError> {
        let main_clone = readable_dir("main_clone", &self.main_clone)?;
        let checkouts = readable_dir("checkouts", &self.checkouts)?;
        let models = readable_dir("models", &self.models)?;
        for (key, other) in [("main_clone", &main_clone), ("checkouts", &checkouts)] {
            if models.starts_with(other) || other.starts_with(&models) {
                return Err(ConfigError::Overlap {
                    key: "models",
                    path: models,
                    inside_key: key,
                    inside: other.clone(),
                });
            }
        }
        let inbox = self.inbox.as_deref().map(|p| readable_dir("inbox", p)).transpose()?;
        if let Some(inbox) = &inbox {
            for (key, other) in [("main_clone", &main_clone), ("checkouts", &checkouts), ("models", &models)] {
                if inbox.starts_with(other) || other.starts_with(inbox) {
                    return Err(ConfigError::Overlap { key: "inbox", path: inbox.clone(), inside_key: key, inside: other.clone() });
                }
            }
        }
        Ok(Config { main_clone, checkouts, models, port: self.port, project_template: self.project_template, inbox })
    }
}

fn readable_dir(key: &'static str, path: &Path) -> Result<PathBuf, ConfigError> {
    let err = |reason: String| ConfigError::Path { key, path: path.to_path_buf(), reason };
    let canonical = fs::canonicalize(path).map_err(|e| err(e.to_string()))?;
    if !canonical.is_dir() {
        return Err(err("not a folder".to_string()));
    }
    fs::read_dir(&canonical).map_err(|e| err(format!("cannot be read: {e}")))?;
    Ok(canonical)
}
