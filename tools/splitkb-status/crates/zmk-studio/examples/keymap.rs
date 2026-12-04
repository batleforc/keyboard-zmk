//! Fetch the keymap of the Lily58 over BLE (read-only), print it, and write
//! `snapshot.json` and `keymap.html` into the directory given as argument.
//!
//! Usage: cargo run -p zmk-studio --example keymap -- <out-dir> [address]

use std::path::PathBuf;

use anyhow::Context;
use zmk_studio::{Legend, StudioClient, render_html, render_text};

const DEFAULT_ADDR: &str = "DE:6F:B0:92:08:F0";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let out_dir = PathBuf::from(args.next().context("usage: keymap <out-dir> [address]")?);
    let addr: bluer::Address = args.next().as_deref().unwrap_or(DEFAULT_ADDR).parse()?;

    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    let device = adapter.device(addr)?;
    if !device.is_connected().await? {
        anyhow::bail!("{addr} is not connected");
    }

    let mut client = StudioClient::connect_ble(&device).await?;
    let snap = client.snapshot().await?;

    print!("{}", render_text(&snap, Legend::Fr));

    std::fs::create_dir_all(&out_dir)?;
    let json = out_dir.join("snapshot.json");
    std::fs::write(&json, serde_json::to_string_pretty(&snap)?)?;
    let html = out_dir.join("keymap.html");
    std::fs::write(&html, render_html(&snap, Legend::Fr))?;
    eprintln!("wrote {} and {}", json.display(), html.display());
    Ok(())
}
