//! BlueZ access: paired devices, ZMK battery levels and active layer over GATT.
//!
//! Battery: a ZMK split keyboard with `CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_PROXY=y`
//! exposes several Battery Level characteristics (0x2A19):
//! - the central half's one, without a User Description descriptor;
//! - one per peripheral half, with a User Description (0x2901) such as "Peripheral 0".
//!
//! Layer: published by the `host_status` firmware module (keyboard-zmk repo) on a custom
//! service, see [`decode_layer`] for the wire format.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use bluer::{Adapter, Address, Device, Uuid, gatt::remote::Characteristic};
use futures::{
    StreamExt,
    stream::{self, BoxStream},
};
use serde::{Deserialize, Serialize};

const BATTERY_SERVICE: Uuid = Uuid::from_u128(0x0000180f_0000_1000_8000_00805f9b34fb);
const BATTERY_LEVEL: Uuid = Uuid::from_u128(0x00002a19_0000_1000_8000_00805f9b34fb);
const USER_DESCRIPTION: Uuid = Uuid::from_u128(0x00002901_0000_1000_8000_00805f9b34fb);
const HOST_STATUS_SERVICE: Uuid = Uuid::from_u128(0x7a4e0001_d5c3_4b6a_9f27_3c1e8b5d2a10);
const HOST_STATUS_CHAR: Uuid = Uuid::from_u128(0x7a4e0002_d5c3_4b6a_9f27_3c1e8b5d2a10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceEntry {
    pub address: Address,
    pub name: String,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Battery {
    /// "Central", or the peripheral's User Description (e.g. "Peripheral 0").
    pub label: String,
    /// 0 is treated as "unknown" (e.g. peripheral half not linked to the central).
    pub level: u8,
    pub is_central: bool,
    /// Estimated remaining runtime, filled from history.
    #[serde(default)]
    pub hours_left: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerState {
    /// Highest active layer index (keymap order).
    pub index: u8,
    /// Its display name (may be empty).
    pub name: String,
    /// Bit i = layer i active.
    pub active_mask: u32,
    /// `None` when the firmware cannot report Caps Word.
    pub caps_word: Option<bool>,
}

/// Wire format (version 1):
/// `[1, highest_index, mask u32 LE ×4, flags, name utf8…]`, flags bit0 = caps word,
/// bit7 = caps word unsupported.
pub fn decode_layer(v: &[u8]) -> Option<LayerState> {
    if v.len() < 7 || v[0] != 1 {
        return None;
    }
    let flags = v[6];
    Some(LayerState {
        index: v[1],
        active_mask: u32::from_le_bytes([v[2], v[3], v[4], v[5]]),
        caps_word: (flags & 0x80 == 0).then_some(flags & 1 != 0),
        name: String::from_utf8_lossy(&v[7..]).into_owned(),
    })
}

/// Paired devices of the adapter, sorted by name.
pub async fn paired_devices(adapter: &Adapter) -> Result<Vec<DeviceEntry>> {
    let mut out = Vec::new();
    for addr in adapter.device_addresses().await? {
        let dev = adapter.device(addr)?;
        if !dev.is_paired().await.unwrap_or(false) {
            continue;
        }
        let name = match dev.alias().await {
            Ok(n) if !n.is_empty() => n,
            _ => addr.to_string(),
        };
        out.push(DeviceEntry { address: addr, name, connected: dev.is_connected().await.unwrap_or(false) });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

/// Picks the first connected device that looks like a ZMK split keyboard,
/// i.e. exposes a peripheral battery characteristic.
pub async fn autodetect(adapter: &Adapter, devices: &[DeviceEntry]) -> Option<Address> {
    for d in devices.iter().filter(|d| d.connected) {
        let Ok(dev) = adapter.device(d.address) else { continue };
        if let Ok(g) = read_gatt(&dev).await
            && g.batteries.iter().any(|(b, _)| !b.is_central)
        {
            log::info!("auto-detected ZMK split keyboard {} [{}]", d.name, d.address);
            return Some(d.address);
        }
    }
    None
}

/// Configured device, else auto-detected one.
pub async fn resolve_device(adapter: &Adapter, configured: Option<Address>) -> Result<Address> {
    if let Some(a) = configured {
        return Ok(a);
    }
    let devices = paired_devices(adapter).await?;
    autodetect(adapter, &devices).await.context("no connected ZMK split keyboard found")
}

/// Result of a full read.
pub struct Reading {
    pub batteries: Vec<Battery>,
    /// Same order as `batteries`.
    pub battery_chars: Vec<Characteristic>,
    pub layer: Option<LayerState>,
    pub layer_char: Option<Characteristic>,
    /// True if we had to (re)connect, i.e. any previous notify session is stale.
    pub reconnected: bool,
}

/// Connects to `addr` if needed and waits for GATT services.
pub async fn ensure_connected(adapter: &Adapter, addr: Address) -> Result<(Device, bool)> {
    let dev = adapter.device(addr)?;
    let reconnected = !dev.is_connected().await?;
    if reconnected {
        log::info!("{addr} not connected, connecting…");
        tokio::time::timeout(Duration::from_secs(15), dev.connect())
            .await
            .context("connection timed out")?
            .context("connection failed")?;
    }
    for _ in 0..50 {
        if dev.is_services_resolved().await? {
            return Ok((dev, reconnected));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    bail!("GATT services not resolved")
}

/// Reads all battery levels (and the layer if the firmware publishes it).
pub async fn read_status(adapter: &Adapter, addr: Address) -> Result<Reading> {
    let (dev, reconnected) = ensure_connected(adapter, addr).await?;
    let g = read_gatt(&dev).await?;
    if g.batteries.is_empty() {
        bail!("no battery service found");
    }
    let (batteries, battery_chars) = g.batteries.into_iter().unzip();
    let (layer, layer_char) = match g.layer {
        Some((l, c)) => (l, Some(c)),
        None => (None, None),
    };
    Ok(Reading { batteries, battery_chars, layer, layer_char, reconnected })
}

/// Live updates pushed by the keyboard.
#[derive(Debug)]
pub enum Event {
    /// (index in `Reading::batteries`, level)
    Battery(usize, u8),
    Layer(LayerState),
}

/// Merged stream of notifications. Ends when every session is closed (e.g. disconnect).
pub async fn subscribe(reading: &Reading) -> Result<BoxStream<'static, Event>> {
    let mut streams: Vec<BoxStream<'static, Event>> = Vec::new();
    for (i, ch) in reading.battery_chars.iter().enumerate() {
        let s = ch.notify().await.with_context(|| format!("notify on battery {i}"))?;
        streams.push(s.filter_map(move |v| async move { v.first().map(|&l| Event::Battery(i, l)) }).boxed());
    }
    if let Some(ch) = &reading.layer_char {
        match ch.notify().await {
            Ok(s) => streams.push(s.filter_map(|v| async move { decode_layer(&v).map(Event::Layer) }).boxed()),
            Err(e) => log::warn!("layer notifications unavailable: {e}"),
        }
    }
    Ok(stream::select_all(streams).boxed())
}

struct Gatt {
    batteries: Vec<(Battery, Characteristic)>,
    layer: Option<(Option<LayerState>, Characteristic)>,
}

async fn read_gatt(dev: &Device) -> Result<Gatt> {
    let mut batteries = Vec::new();
    let mut layer = None;
    for service in dev.services().await? {
        let uuid = service.uuid().await?;
        if uuid == HOST_STATUS_SERVICE {
            for ch in service.characteristics().await? {
                if ch.uuid().await? == HOST_STATUS_CHAR {
                    let state = ch.read().await.ok().and_then(|v| decode_layer(&v));
                    layer = Some((state, ch));
                }
            }
            continue;
        }
        if uuid != BATTERY_SERVICE {
            continue;
        }
        for ch in service.characteristics().await? {
            if ch.uuid().await? != BATTERY_LEVEL {
                continue;
            }
            let Some(&level) = ch.read().await?.first() else { continue };

            let mut description = None;
            for desc in ch.descriptors().await? {
                if desc.uuid().await? == USER_DESCRIPTION {
                    // The descriptor's presence is what matters; its text is just a label.
                    let raw = desc.read().await.unwrap_or_default();
                    description = Some(String::from_utf8_lossy(&raw).trim_end_matches('\0').trim().to_owned());
                }
            }
            let (label, is_central) = match description {
                None => ("Central".to_owned(), true),
                Some(d) if d.is_empty() => ("Peripheral".to_owned(), false),
                Some(d) => (d, false),
            };
            batteries.push((Battery { label, level, is_central, hours_left: None }, ch));
        }
    }
    // Central first, then peripherals by label.
    batteries.sort_by(|(a, _), (b, _)| b.is_central.cmp(&a.is_central).then(a.label.cmp(&b.label)));
    Ok(Gatt { batteries, layer })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_decoding() {
        let v = [1, 2, 0b101, 0, 0, 0, 0x01, b'r', b'a', b'i', b's', b'e'];
        let l = decode_layer(&v).unwrap();
        assert_eq!(l, LayerState { index: 2, name: "raise".into(), active_mask: 5, caps_word: Some(true) });
        let l = decode_layer(&[1, 0, 1, 0, 0, 0, 0x80]).unwrap();
        assert_eq!(l.caps_word, None);
        assert!(l.name.is_empty());
        assert!(decode_layer(&[2, 0, 0, 0, 0, 0, 0]).is_none());
        assert!(decode_layer(&[1, 0]).is_none());
    }
}
