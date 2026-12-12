use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

/// Fallback settings read from `~/.config/sentry-cli/config.toml`.
/// Flags and environment variables take precedence.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub auth_token: Option<String>,
    pub org: Option<String>,
    pub project: Option<String>,
    pub url: Option<String>,
}

/// `$SENTRY_CONFIG`, else `$XDG_CONFIG_HOME/sentry-cli/config.toml`,
/// else `~/.config/sentry-cli/config.toml`.
pub fn path() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if let Some(p) = var("SENTRY_CONFIG") {
        return Some(p.into());
    }
    let base = match var("XDG_CONFIG_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::home_dir()?.join(".config"),
    };
    Some(base.join("sentry-cli").join("config.toml"))
}

pub fn load() -> Result<Config> {
    let Some(path) = path() else {
        return Ok(Config::default());
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}
