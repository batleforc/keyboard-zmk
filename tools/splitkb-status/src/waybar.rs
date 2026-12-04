//! `splitkb-status waybar`: JSON lines for a waybar `custom` module (`return-type: json`).
//! Reads the daemon's socket; keeps retrying while the daemon is down.

use std::{io::Write, time::Duration};

use serde_json::json;

use crate::{
    ipc,
    state::{KeyboardState, Status, layer_label},
};

pub async fn run(low: u8, critical: u8) -> anyhow::Result<()> {
    let mut last = String::new();
    loop {
        match ipc::Client::connect().await {
            Ok(mut client) => {
                while let Some(state) = client.next().await {
                    emit(&mut last, render(&state, low, critical))?;
                }
            }
            Err(_) => emit(
                &mut last,
                json!({"text": "⌨ –", "tooltip": "splitkb-status daemon not running", "class": "disconnected"}),
            )?,
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

fn emit(last: &mut String, v: serde_json::Value) -> anyhow::Result<()> {
    let line = v.to_string();
    if *last != line {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{line}")?;
        out.flush()?;
        *last = line;
    }
    Ok(())
}

pub fn render(s: &KeyboardState, low: u8, critical: u8) -> serde_json::Value {
    let title = s.name.clone().unwrap_or_else(|| "splitkb-status".into());
    let tooltip = std::iter::once(title).chain(s.summary_lines()).collect::<Vec<_>>().join("\n");
    match s.status {
        Status::Connected => {
            let levels = s
                .batteries
                .iter()
                .map(|b| if b.level == 0 { "?".into() } else { format!("{}%", b.level) })
                .collect::<Vec<_>>()
                .join(" ");
            let mut text = format!("⌨ {levels}");
            if let Some(l) = s.layer.as_ref().filter(|l| l.index > 0) {
                text.push_str(&format!(" · {}", layer_label(l)));
            }
            if s.layer.as_ref().is_some_and(|l| l.caps_word == Some(true)) {
                text.push_str(" ⇪");
            }
            let lowest = s.lowest_level();
            let class = match lowest {
                Some(l) if l <= critical => "critical",
                Some(l) if l <= low => "low",
                _ => "normal",
            };
            let mut classes = vec![class.to_owned()];
            if let Some(l) = &s.layer {
                classes.push(format!("layer-{}", l.index));
            }
            json!({"text": text, "tooltip": tooltip, "class": classes, "percentage": lowest.unwrap_or(0)})
        }
        Status::Searching => json!({"text": "⌨ –", "tooltip": tooltip, "class": "searching"}),
        Status::Error(_) => json!({"text": "⌨ !", "tooltip": tooltip, "class": "disconnected"}),
    }
}
