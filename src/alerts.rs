//! Desktop notifications when a half's battery runs low.

use std::collections::HashMap;

use crate::state::{KeyboardState, Status};

/// Hysteresis: re-arm once the level is this far above the threshold (i.e. after charging).
const REARM_MARGIN: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Ok,
    Low,
    Critical,
}

pub struct Alerts {
    enabled: bool,
    low: u8,
    critical: u8,
    /// label -> last level we notified for.
    notified: HashMap<String, Level>,
}

impl Alerts {
    pub fn new(enabled: bool, low: u8, critical: u8) -> Self {
        Self { enabled, low, critical: critical.min(low), notified: HashMap::new() }
    }

    pub fn check(&mut self, state: &KeyboardState) {
        if !self.enabled || state.status != Status::Connected {
            return;
        }
        let name = state.name.as_deref().unwrap_or("Keyboard");
        for b in &state.batteries {
            if b.level == 0 {
                continue; // unknown
            }
            let current = if b.level <= self.critical {
                Level::Critical
            } else if b.level <= self.low {
                Level::Low
            } else {
                Level::Ok
            };
            let prev = self.notified.get(&b.label).copied().unwrap_or(Level::Ok);
            if current > prev {
                self.notified.insert(b.label.clone(), current);
                notify(name, &b.label, b.level, current == Level::Critical);
            } else if current == Level::Ok && b.level > self.low + REARM_MARGIN {
                self.notified.remove(&b.label);
            }
        }
    }
}

fn notify(name: &str, label: &str, level: u8, critical: bool) {
    let summary = format!("{name}: {label} battery {level}%");
    let body = if critical { "Charge it now." } else { "Battery is getting low." };
    log::info!("alert: {summary}");
    let summary_owned = summary.clone();
    // notify-rust is blocking; keep it off the event loop.
    tokio::task::spawn_blocking(move || {
        let res = notify_rust::Notification::new()
            .appname("splitkb-status")
            .summary(&summary_owned)
            .body(body)
            .icon(if critical { "battery-caution" } else { "battery-low" })
            .urgency(if critical { notify_rust::Urgency::Critical } else { notify_rust::Urgency::Normal })
            .show();
        if let Err(e) = res {
            log::warn!("cannot show notification: {e}");
        }
    });
}
