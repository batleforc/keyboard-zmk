//! `splitkb-status keymap`: view or save the keymap read through ZMK Studio.
//!
//! Reading the keyboard is explicit (`show --refresh`, `dump`) and prefers USB: over BLE,
//! Studio's large responses compete with key reports and can make the firmware drop one
//! (e.g. a Shift release, leaving Shift stuck on the host). Otherwise the last saved
//! snapshot (`~/.cache/splitkb-status/keymap.json`) is used and the keyboard is not touched.

use std::{
    fs,
    io::{BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use zmk_studio::{KeymapSnapshot, Legend, StudioClient, render_html, render_text};

use crate::{KeymapCmd, Via, ble, config::Config};

pub async fn run(config: &Config, cmd: KeymapCmd) -> Result<()> {
    match cmd {
        KeymapCmd::Show { text, legend, from, refresh, via, yes } => {
            let legend = parse_legend(legend.as_deref().unwrap_or(&config.keymap_legend))?;
            let snap = if refresh {
                read_keyboard(config, via, yes).await?
            } else {
                let path = from.unwrap_or(cache_dir()?.join("keymap.json"));
                match load(&path) {
                    Ok(s) => s,
                    Err(e) if !path.exists() => {
                        let msg = "No saved keymap yet: run `splitkb-status keymap show --refresh` \
                                   (left half plugged in over USB preferably).";
                        if !std::io::stdin().is_terminal() {
                            desktop_notification(msg);
                        }
                        return Err(e).context(msg);
                    }
                    Err(e) => return Err(e),
                }
            };
            if text {
                print!("{}", render_text(&snap, legend));
                return Ok(());
            }
            let html = cache_dir()?.join("keymap.html");
            fs::write(&html, render_html(&snap, legend))?;
            println!("{}", html.display());
            if let Err(e) = std::process::Command::new("xdg-open").arg(&html).spawn() {
                log::warn!("cannot open a browser ({e}); open the file above");
            }
            Ok(())
        }
        KeymapCmd::Dump { dir, legend, via, yes } => {
            let legend = parse_legend(legend.as_deref().unwrap_or(&config.keymap_legend))?;
            let snap = read_keyboard(config, via, yes).await?;
            fs::create_dir_all(&dir)?;
            let files = [
                ("keymap.json", serde_json::to_string_pretty(&snap)? + "\n"),
                ("keymap.html", render_html(&snap, legend)),
                ("keymap.txt", render_text(&snap, legend)),
            ];
            for (name, content) in files {
                let path = dir.join(name);
                fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
                println!("{}", path.display());
            }
            Ok(())
        }
    }
}

fn cache_dir() -> Result<PathBuf> {
    let dir = directories::ProjectDirs::from("", "", "splitkb-status")
        .context("no cache directory")?
        .cache_dir()
        .to_path_buf();
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn parse_legend(s: &str) -> Result<Legend> {
    match s.to_lowercase().as_str() {
        "fr" | "azerty" => Ok(Legend::Fr),
        "us" | "qwerty" => Ok(Legend::Us),
        other => bail!("unknown legend `{other}` (use `us` or `fr`)"),
    }
}

fn load(path: &Path) -> Result<KeymapSnapshot> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut snap: KeymapSnapshot = serde_json::from_str(&text).context("not a keymap snapshot")?;
    snap.relabel();
    Ok(snap)
}

/// Reads the keymap from the keyboard (USB if available, else BLE after confirmation)
/// and refreshes the cached snapshot.
async fn read_keyboard(config: &Config, via: Via, yes: bool) -> Result<KeymapSnapshot> {
    let usb = zmk_studio::find_usb_ports();
    let use_usb = match via {
        Via::Usb if usb.is_empty() => bail!("no ZMK keyboard on USB (plug in the left half)"),
        Via::Usb => true,
        Via::Ble => false,
        Via::Auto => !usb.is_empty(),
    };

    let snap = if use_usb {
        if usb.len() > 1 {
            log::warn!("several ZMK USB ports ({usb:?}); using {}", usb[0].display());
        }
        log::info!("reading keymap via USB ({})…", usb[0].display());
        let mut client = StudioClient::connect_usb(&usb[0])?;
        client.snapshot().await?
    } else {
        eprintln!(
            "⚠ Reading the keymap over Bluetooth. During ~10 s the keyboard may drop key \
             presses/releases (a modifier can stay stuck).\n  Don't type meanwhile, or plug \
             the left half in over USB to avoid this entirely."
        );
        if !yes && !confirm("Read over Bluetooth now?")? {
            bail!("aborted");
        }
        let session = bluer::Session::new().await.context("cannot reach BlueZ over D-Bus")?;
        let adapter = session.default_adapter().await?;
        let addr = ble::resolve_device(&adapter, config.device_address()).await?;
        let (dev, _) = ble::ensure_connected(&adapter, addr).await?;
        log::info!("reading keymap from {addr} via Bluetooth (paced)…");
        let mut client = StudioClient::connect_ble(&dev).await?;
        let snap = client.snapshot().await?;
        eprintln!("Done. If a modifier seems stuck, press and release it once.");
        snap
    };

    let cache = cache_dir()?.join("keymap.json");
    fs::write(&cache, serde_json::to_string_pretty(&snap)? + "\n")?;
    Ok(snap)
}

fn confirm(question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("refusing to read over Bluetooth without confirmation (pass --yes or use USB)");
    }
    eprint!("{question} [y/N] ");
    std::io::stderr().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes" | "o" | "oui"))
}

fn desktop_notification(body: &str) {
    let _ = notify_rust::Notification::new().appname("splitkb-status").summary("Keymap").body(body).show();
}
