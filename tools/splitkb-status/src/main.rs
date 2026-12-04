//! splitkb-status — status tools for ZMK split keyboards over BLE (BlueZ):
//! tray + waybar battery/layer monitor, low-battery alerts, history, keymap viewer, flashing.

mod alerts;
mod ble;
mod config;
mod daemon;
mod flash;
mod history;
mod ipc;
mod keymap;
mod state;
mod tray;
mod waybar;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};

use config::Config;
use state::{KeyboardState, Status};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the monitor (default): tray icon, alerts, history, state socket for waybar.
    Run {
        /// No tray icon (e.g. when only using the waybar module).
        #[arg(long)]
        no_tray: bool,
    },
    /// Print the current state once and exit.
    Once {
        #[arg(long)]
        json: bool,
    },
    /// Stream JSON for a waybar `custom` module (needs the monitor running).
    Waybar,
    /// Show the recorded battery history and runtime estimates.
    History,
    /// Read the keymap from the keyboard (ZMK Studio over BLE).
    Keymap {
        #[command(subcommand)]
        action: KeymapCmd,
    },
    /// Flash the firmware (guided; you trigger it, nothing is automatic).
    Flash {
        /// Which half to flash.
        #[arg(value_enum, default_value = "both")]
        side: flash::Side,
        /// Use local .uf2 files from DIR (or `firmware_local_dir`) instead of GitHub Actions.
        #[arg(long, value_name = "DIR", num_args = 0..=1)]
        local: Option<Option<PathBuf>>,
        /// GitHub Actions run id (default: latest successful run).
        #[arg(long, conflicts_with = "local")]
        run: Option<u64>,
        /// Only use builds from this branch (e.g. main).
        #[arg(long, conflicts_with_all = ["local", "run"])]
        branch: Option<String>,
        /// Filesystem label of the UF2 bootloader drive.
        #[arg(long, default_value = "NICENANO")]
        label: String,
        /// Don't ask for confirmation.
        #[arg(short, long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum KeymapCmd {
    /// Show the last saved keymap (HTML in the browser, or --text). Doesn't touch the keyboard
    /// unless --refresh.
    Show {
        #[arg(long)]
        text: bool,
        /// Key legends: us or fr (default from config `keymap_legend`).
        #[arg(long)]
        legend: Option<String>,
        /// Render this snapshot file instead of the saved one.
        #[arg(long, value_name = "FILE.json", conflicts_with = "refresh")]
        from: Option<PathBuf>,
        /// Read the keymap from the keyboard first (USB preferred).
        #[arg(long)]
        refresh: bool,
        /// Transport for --refresh.
        #[arg(long, value_enum, default_value = "auto")]
        via: Via,
        /// Don't ask before reading over Bluetooth.
        #[arg(short, long)]
        yes: bool,
    },
    /// Read the keymap from the keyboard and save keymap.json/.html/.txt into DIR
    /// (e.g. your zmk-config repo).
    Dump {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        legend: Option<String>,
        #[arg(long, value_enum, default_value = "auto")]
        via: Via,
        /// Don't ask before reading over Bluetooth.
        #[arg(short, long)]
        yes: bool,
    },
}

/// How to reach ZMK Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Via {
    /// USB if the keyboard is plugged in, else Bluetooth (with confirmation).
    Auto,
    Usb,
    Ble,
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    let config = Config::load();

    match cli.command.unwrap_or(Cmd::Run { no_tray: false }) {
        Cmd::Run { no_tray } => daemon::run(!no_tray).await,
        Cmd::Once { json } => once(&config, json).await,
        Cmd::Waybar => waybar::run(config.low_threshold, config.critical_threshold).await,
        Cmd::History => {
            print_history();
            Ok(())
        }
        Cmd::Keymap { action } => keymap::run(&config, action).await,
        Cmd::Flash { side, local, run, branch, label, yes } => {
            tokio::task::block_in_place(|| flash::run(&config, flash::Options { side, local, run, branch, label, yes }))
        }
    }
}

/// From the running daemon if any, else a direct one-shot read.
async fn once(config: &Config, json: bool) -> Result<()> {
    let state = match ipc::Client::connect().await {
        Ok(mut c) => c.next().await.unwrap_or_default(),
        Err(_) => read_direct(config).await?,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&state)?);
    } else {
        println!("{}", state.name.as_deref().unwrap_or("-"));
        for l in state.summary_lines() {
            println!("  {l}");
        }
    }
    match state.status {
        Status::Connected => Ok(()),
        _ => std::process::exit(1),
    }
}

async fn read_direct(config: &Config) -> Result<KeyboardState> {
    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    let addr = ble::resolve_device(&adapter, config.device_address()).await?;
    let mut s = KeyboardState { address: Some(addr.to_string()), ..Default::default() };
    s.name = adapter.device(addr)?.alias().await.ok();
    match ble::read_status(&adapter, addr).await {
        Ok(r) => {
            s.status = Status::Connected;
            s.batteries = r.batteries;
            s.layer = r.layer;
            if config.history {
                let h = history::History::load();
                for b in &mut s.batteries {
                    b.hours_left = h.hours_left(&addr.to_string(), &b.label, b.level);
                }
            }
        }
        Err(e) => s.status = Status::Error(format!("{e:#}")),
    }
    Ok(s)
}

fn print_history() {
    let h = history::History::load();
    let rows = h.summary();
    if rows.is_empty() {
        println!("No history yet ({}).", history::path().map_or("-".into(), |p| p.display().to_string()));
        return;
    }
    for (addr, label, since, level, n, hours) in rows {
        let days = (history::now().saturating_sub(since)) as f64 / 86400.0;
        println!(
            "{addr}  {label:14} {level:3}%  {}  ({n} points over {days:.1} d)",
            hours.map_or("estimate: not enough data".into(), |h| format!("left: {}", state::format_duration(h)))
        );
    }
    if let Some(p) = history::path() {
        println!("\nRaw data: {}", p.display());
    }
}
