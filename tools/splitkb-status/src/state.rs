//! Snapshot of the keyboard as seen by the daemon; shared with the tray, IPC clients
//! (waybar, `once`) as JSON.

use serde::{Deserialize, Serialize};

use crate::ble::{Battery, LayerState};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "message", rename_all = "lowercase")]
pub enum Status {
    #[default]
    Searching,
    Error(String),
    Connected,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KeyboardState {
    pub status: Status,
    pub name: Option<String>,
    pub address: Option<String>,
    pub batteries: Vec<Battery>,
    /// `None` if the firmware does not publish it (host_status module not flashed).
    pub layer: Option<LayerState>,
}

impl KeyboardState {
    /// Lowest known level (0 = unknown is ignored).
    pub fn lowest_level(&self) -> Option<u8> {
        if self.status != Status::Connected {
            return None;
        }
        self.batteries.iter().map(|b| b.level).filter(|&l| l > 0).min()
    }

    /// Human lines, e.g. "Central: 72% (~5 d)".
    pub fn summary_lines(&self) -> Vec<String> {
        match &self.status {
            Status::Searching => vec!["No ZMK keyboard found".into()],
            Status::Error(e) => vec![e.clone()],
            Status::Connected => {
                let mut lines: Vec<String> = self
                    .batteries
                    .iter()
                    .map(|b| {
                        let level = if b.level == 0 { "?".to_owned() } else { format!("{}%", b.level) };
                        match b.hours_left {
                            Some(h) => format!("{}: {level} ({})", b.label, format_duration(h)),
                            None => format!("{}: {level}", b.label),
                        }
                    })
                    .collect();
                if let Some(l) = &self.layer {
                    lines.push(format!("Layer: {}", layer_label(l)));
                    if l.caps_word == Some(true) {
                        lines.push("Caps Word: on".into());
                    }
                }
                lines
            }
        }
    }
}

pub fn layer_label(l: &crate::ble::LayerState) -> String {
    if l.name.is_empty() { format!("#{}", l.index) } else { l.name.clone() }
}

/// "~5 d", "~14 h"
pub fn format_duration(hours: f64) -> String {
    if hours >= 48.0 { format!("~{:.0} d", hours / 24.0) } else { format!("~{:.0} h", hours) }
}
