use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Deserialize, Default)]
pub struct Config {
    pub collector_url: Option<String>,
    pub port: Option<u16>,
    pub bind: Option<String>,
    pub max_hosts: Option<usize>,
    pub interval: Option<u64>,
    pub stale_secs: Option<u64>,
    pub api_key: Option<String>,
}

impl Config {
    pub fn load() -> Self {
        let path = config_path();
        match std::fs::read_to_string(&path) {
            Ok(contents) => toml::from_str(&contents).unwrap_or_else(|e| {
                eprintln!("Warning: invalid config at {}: {e}", path.display());
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }
}

fn config_path() -> PathBuf {
    dirs_next().join("config.toml")
}

fn dirs_next() -> PathBuf {
    if let Some(config_dir) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(config_dir).join("pimon")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config").join("pimon")
    } else {
        PathBuf::from(".config").join("pimon")
    }
}
