//! Persistent settings, stored in `~/.config/splitkb-status/config.toml`.

use std::{fs, path::PathBuf, time::Duration};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Bluetooth address of the keyboard to monitor (e.g. "DE:6F:B0:92:08:F0").
    /// When unset, the first connected ZMK split keyboard is auto-detected.
    pub device: Option<String>,
    /// Seconds between two full reads (live values come from notifications).
    pub interval_secs: u64,

    /// Desktop notification when a half drops to these levels.
    pub notifications: bool,
    pub low_threshold: u8,
    pub critical_threshold: u8,

    /// Keep a battery history and estimate the remaining runtime.
    pub history: bool,

    /// Key legends for `keymap`: "us" or "fr" (AZERTY).
    pub keymap_legend: String,

    /// GitHub repo whose Actions build the firmware, e.g. "user/zmk-config" (for `flash`).
    pub firmware_repo: Option<String>,
    pub firmware_workflow: String,
    pub firmware_artifact: String,
    /// Directory with locally built .uf2 files (for `flash --local`).
    pub firmware_local_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            device: None,
            interval_secs: 180,
            notifications: true,
            low_threshold: 20,
            critical_threshold: 10,
            history: true,
            keymap_legend: "us".into(),
            firmware_repo: None,
            firmware_workflow: "build.yml".into(),
            firmware_artifact: "firmware".into(),
            firmware_local_dir: None,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "splitkb-status").map(|d| d.config_dir().join("config.toml"))
    }

    /// Loads the config, falling back to defaults if missing or invalid.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).unwrap_or_else(|e| {
                log::warn!("invalid config {}: {e}, using defaults", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path().context("no home directory")?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&path, toml::to_string_pretty(self)?).with_context(|| format!("writing {}", path.display()))
    }

    pub fn device_address(&self) -> Option<bluer::Address> {
        self.device.as_deref().and_then(|s| s.parse().ok())
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.interval_secs.max(10))
    }
}
