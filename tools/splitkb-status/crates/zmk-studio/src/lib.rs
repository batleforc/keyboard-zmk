//! ZMK Studio RPC client over BLE, and keymap rendering.
//!
//! [`StudioClient::connect_ble`] opens the Studio RPC channel on a connected,
//! bonded keyboard and [`StudioClient::snapshot`] fetches the keymap with
//! read-only RPCs only. The resulting [`KeymapSnapshot`] is serializable and
//! self-sufficient: [`render_html`] and [`render_text`] work from it offline.

mod client;
mod fr_data;
pub mod framing;
mod hid;
mod labels;
mod render;

/// Generated protobuf types (from zmk-studio-messages, see `proto/`).
#[allow(clippy::all, missing_docs)]
pub mod proto {
    pub mod zmk {
        pub mod studio {
            include!(concat!(env!("OUT_DIR"), "/zmk.studio.rs"));
        }
        pub mod meta {
            include!(concat!(env!("OUT_DIR"), "/zmk.meta.rs"));
        }
        pub mod core {
            include!(concat!(env!("OUT_DIR"), "/zmk.core.rs"));
        }
        pub mod behaviors {
            include!(concat!(env!("OUT_DIR"), "/zmk.behaviors.rs"));
        }
        pub mod keymap {
            include!(concat!(env!("OUT_DIR"), "/zmk.keymap.rs"));
        }
    }
}

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use client::{
    BLE_PACING, RPC_CHRC_UUID, SERVICE_UUID, StudioClient, ZMK_USB_PID, ZMK_USB_VID, find_usb_ports,
};
pub use labels::BindingLabel;
pub use render::{render_html, render_text};

/// Which legend to print on keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Legend {
    /// Names as on a US ANSI keyboard (ZMK key names).
    Us,
    /// Labels as printed on a French AZERTY layout, i.e. what the host types
    /// when configured with the French layout.
    Fr,
}

/// Everything needed to render a keymap offline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeymapSnapshot {
    /// Device name reported by the firmware (`CONFIG_ZMK_KEYBOARD_NAME`).
    pub device_name: String,
    /// Serial number, hex encoded (may be empty).
    pub serial_number: String,
    /// Whether Studio was unlocked when the snapshot was taken.
    pub unlocked: bool,
    /// Name of the active physical layout.
    pub layout_name: String,
    /// Key geometry of the active physical layout, in keymap position order.
    pub keys: Vec<KeyGeometry>,
    /// Layers in display (index) order.
    pub layers: Vec<Layer>,
    /// Number of additional layers that could still be added in Studio.
    pub available_layers: u32,
    /// Behavior local id -> display name.
    pub behaviors: BTreeMap<u32, String>,
}

/// Physical position of one key. Lengths are in hundredths of a key unit
/// (100 = 1u), the rotation `r` is in hundredths of a degree around
/// (`rx`, `ry`), as reported by ZMK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyGeometry {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub r: i32,
    pub rx: i32,
    pub ry: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    /// Stable layer id (what layer behaviors reference).
    pub id: u32,
    pub name: String,
    /// One binding per key position.
    pub bindings: Vec<Binding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    /// Behavior local id (key of [`KeymapSnapshot::behaviors`]).
    pub behavior_id: i32,
    /// Behavior display name, e.g. "Key Press".
    pub behavior: String,
    pub param1: u32,
    pub param2: u32,
    /// Decoded label with US legends.
    pub label_us: BindingLabel,
    /// Decoded label with French AZERTY legends.
    pub label_fr: BindingLabel,
}

impl Binding {
    pub fn label(&self, legend: Legend) -> &BindingLabel {
        match legend {
            Legend::Us => &self.label_us,
            Legend::Fr => &self.label_fr,
        }
    }
}

impl KeymapSnapshot {
    /// Recompute every binding label from the raw behavior/params (e.g. after
    /// loading a snapshot produced by an older version of this crate).
    pub fn relabel(&mut self) {
        let names: Vec<(u32, String)> =
            self.layers.iter().map(|l| (l.id, l.name.clone())).collect();
        for layer in &mut self.layers {
            for b in &mut layer.bindings {
                let (us, fr) = labels::both(&b.behavior, b.param1, b.param2, &names);
                b.label_us = us;
                b.label_fr = fr;
            }
        }
    }
}
