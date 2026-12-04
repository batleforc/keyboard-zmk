//! Human labels for behavior bindings.
//!
//! Behaviors are identified by the display name the firmware reports
//! (`display-name` in ZMK's `dts/behaviors/*.dtsi`). Layer parameters of
//! `&mo`, `&lt`, `&to`, `&tog` and `&sl` are layer *ids* (stable identifiers,
//! which differ from the display index once layers are reordered in Studio).

use serde::{Deserialize, Serialize};

use crate::Legend;
use crate::hid::{hold_mod_label, usage_label};

/// Decoded label of one binding: a main legend and an optional secondary one
/// (hold action of a hold-tap, "sticky"...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingLabel {
    pub main: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
}

impl BindingLabel {
    fn main(s: impl Into<String>) -> Self {
        BindingLabel {
            main: s.into(),
            sub: None,
        }
    }
    fn with_sub(main: impl Into<String>, sub: impl Into<String>) -> Self {
        BindingLabel {
            main: main.into(),
            sub: Some(sub.into()),
        }
    }

    /// One-line form: `main` or `main/sub`.
    pub fn text(&self) -> String {
        match &self.sub {
            Some(s) => format!("{}/{}", self.main, s),
            None => self.main.clone(),
        }
    }
}

/// Coarse category of a binding, used for styling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Key,
    Layer,
    Transparent,
    None,
    System,
    Other,
}

pub fn kind(behavior: &str) -> Kind {
    match normalize(behavior).as_str() {
        "keypress" | "modtap" | "stickykey" | "keytoggle" | "graveescape" | "keyrepeat"
        | "capsword" => Kind::Key,
        "momentarylayer" | "layertap" | "tolayer" | "togglelayer" | "stickylayer" => Kind::Layer,
        "transparent" => Kind::Transparent,
        "none" => Kind::None,
        "bluetooth" | "outputselection" | "bootloader" | "reset" | "externalpower"
        | "studiounlock" | "underglow" | "backlight" => Kind::System,
        _ => Kind::Other,
    }
}

fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn layer_name(id: u32, layers: &[(u32, String)]) -> String {
    layers
        .iter()
        .find(|(lid, _)| *lid == id)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| format!("L{id}"))
}

fn bt_label(p1: u32, p2: u32) -> String {
    match p1 {
        0 => "BT_CLR".into(),
        1 => "BT_NXT".into(),
        2 => "BT_PRV".into(),
        3 => format!("BT_SEL {p2}"),
        4 => "BT_CLR_ALL".into(),
        5 => format!("BT_DISC {p2}"),
        _ => format!("BT {p1} {p2}"),
    }
}

fn out_label(p1: u32) -> String {
    match p1 {
        0 => "OUT_TOG".into(),
        1 => "OUT_USB".into(),
        2 => "OUT_BLE".into(),
        _ => format!("OUT {p1}"),
    }
}

fn ext_power_label(p1: u32) -> String {
    match p1 {
        0 => "EP_OFF".into(),
        1 => "EP_ON".into(),
        2 => "EP_TOG".into(),
        _ => format!("EP {p1}"),
    }
}

/// Decode a binding into a label for the given legend.
/// `layers` maps layer ids to names.
pub fn label(
    behavior: &str,
    p1: u32,
    p2: u32,
    layers: &[(u32, String)],
    legend: Legend,
) -> BindingLabel {
    let key = |v| usage_label(v, legend);
    match normalize(behavior).as_str() {
        "keypress" => BindingLabel::main(key(p1)),
        "modtap" => BindingLabel::with_sub(key(p2), hold_mod_label(p1, legend)),
        "layertap" => BindingLabel::with_sub(key(p2), layer_name(p1, layers)),
        "stickykey" => BindingLabel::with_sub(key(p1), "sticky"),
        "keytoggle" => BindingLabel::with_sub(key(p1), "toggle"),
        "momentarylayer" => BindingLabel::main(format!("MO {}", layer_name(p1, layers))),
        "tolayer" => BindingLabel::main(format!("TO {}", layer_name(p1, layers))),
        "togglelayer" => BindingLabel::main(format!("TG {}", layer_name(p1, layers))),
        "stickylayer" => BindingLabel::main(format!("SL {}", layer_name(p1, layers))),
        "transparent" => BindingLabel::main("▽"),
        "none" => BindingLabel::main("✕"),
        "bluetooth" => BindingLabel::main(bt_label(p1, p2)),
        "outputselection" => BindingLabel::main(out_label(p1)),
        "externalpower" => BindingLabel::main(ext_power_label(p1)),
        "bootloader" => BindingLabel::main("Bootloader"),
        "reset" => BindingLabel::main("Reset"),
        "capsword" => BindingLabel::main("CapsWord"),
        "keyrepeat" => BindingLabel::main("Repeat"),
        "graveescape" => BindingLabel::main("Esc/`"),
        "studiounlock" => BindingLabel::main("Studio Unlock"),
        _ => {
            let mut s = behavior.to_string();
            if p1 != 0 || p2 != 0 {
                s.push_str(&format!(" {p1}"));
            }
            if p2 != 0 {
                s.push_str(&format!(" {p2}"));
            }
            BindingLabel::main(s)
        }
    }
}

/// Labels for both legends: `(us, fr)`.
pub fn both(
    behavior: &str,
    p1: u32,
    p2: u32,
    layers: &[(u32, String)],
) -> (BindingLabel, BindingLabel) {
    (
        label(behavior, p1, p2, layers, Legend::Us),
        label(behavior, p1, p2, layers, Legend::Fr),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn kb(id: u32) -> u32 {
        (0x07 << 16) | id
    }
    const LS: u32 = 0x02 << 24;
    const RA: u32 = 0x40 << 24;

    fn layers() -> Vec<(u32, String)> {
        vec![(0, "Base".into()), (1, "Lower".into()), (2, "Raise".into())]
    }

    fn us(b: &str, p1: u32, p2: u32) -> String {
        label(b, p1, p2, &layers(), Legend::Us).text()
    }
    fn fr(b: &str, p1: u32, p2: u32) -> String {
        label(b, p1, p2, &layers(), Legend::Fr).text()
    }

    #[test]
    fn plain_keys() {
        assert_eq!(us("Key Press", kb(0x14), 0), "Q"); // Q
        assert_eq!(fr("Key Press", kb(0x14), 0), "A");
        assert_eq!(us("Key Press", kb(0x33), 0), ";"); // SEMI
        assert_eq!(fr("Key Press", kb(0x33), 0), "M");
        assert_eq!(fr("Key Press", kb(0x04), 0), "Q"); // A
        assert_eq!(fr("Key Press", kb(0x1A), 0), "Z"); // W
        assert_eq!(fr("Key Press", kb(0x10), 0), ","); // M
        assert_eq!(us("Key Press", kb(0x29), 0), "Esc");
        assert_eq!(fr("Key Press", kb(0x29), 0), "Esc");
        assert_eq!(fr("Key Press", kb(0x1E), 0), "&"); // N1
        assert_eq!(fr("Key Press", kb(0x35), 0), "²"); // GRAVE
        assert_eq!(fr("Key Press", kb(0x1F), 0), "é"); // N2, not upper-cased
        assert_eq!(fr("Key Press", LS | kb(0x31), 0), "µ"); // PIPE
        assert_eq!(fr("Key Press", kb(0xE6), 0), "AltGr");
        assert_eq!(us("Key Press", kb(0xE1), 0), "LShift");
        assert_eq!(us("Key Press", kb(0x52), 0), "↑");
    }

    #[test]
    fn page_zero_is_keyboard_page() {
        assert_eq!(us("Key Press", 0x14, 0), "Q");
    }

    #[test]
    fn implicit_modifiers() {
        // EXCL = LS(N1)
        assert_eq!(us("Key Press", LS | kb(0x1E), 0), "!");
        assert_eq!(fr("Key Press", LS | kb(0x1E), 0), "1");
        // FR_GT = LS(NON_US_BACKSLASH), FR_LT = NON_US_BACKSLASH
        assert_eq!(fr("Key Press", LS | kb(0x64), 0), ">");
        assert_eq!(fr("Key Press", kb(0x64), 0), "<");
        // FR_AT_SIGN = RA(N0); right shift treated like left shift
        assert_eq!(fr("Key Press", RA | kb(0x27), 0), "@");
        assert_eq!(fr("Key Press", (0x20 << 24) | kb(0x1E), 0), "1");
        // Ctrl+C
        assert_eq!(us("Key Press", (0x01 << 24) | kb(0x06), 0), "LC(C)");
        assert_eq!(fr("Key Press", (0x01 << 24) | kb(0x14), 0), "LC(A)");
        // LS(LC(Z)) - outermost modifier first in ZMK bit order
        assert_eq!(us("Key Press", (0x03 << 24) | kb(0x1D), 0), "LC(LS(Z))");
    }

    #[test]
    fn consumer_page() {
        assert_eq!(us("Key Press", (0x0C << 16) | 0xE9, 0), "Vol+");
        assert_eq!(fr("Key Press", (0x0C << 16) | 0xCD, 0), "Play/Pause");
        assert_eq!(us("Key Press", (0x0C << 16) | 0x999, 0), "C_0x999");
    }

    #[test]
    fn layers_use_ids() {
        assert_eq!(us("Momentary Layer", 1, 0), "MO Lower");
        let reordered = vec![(2, "Raise".into()), (0, "Base".into())];
        assert_eq!(
            label("To Layer", 2, 0, &reordered, Legend::Us).text(),
            "TO Raise"
        );
        assert_eq!(us("Toggle Layer", 7, 0), "TG L7");
        assert_eq!(us("Sticky Layer", 2, 0), "SL Raise");
        assert_eq!(fr("Layer-Tap", 1, kb(0x2C)), "Space/Lower");
    }

    #[test]
    fn hold_taps_and_misc() {
        assert_eq!(us("Mod-Tap", kb(0xE1), kb(0x04)), "A/Shift");
        assert_eq!(fr("Mod-Tap", kb(0xE1), kb(0x04)), "Q/Shift");
        assert_eq!(us("Transparent", 0, 0), "▽");
        assert_eq!(us("None", 0, 0), "✕");
        assert_eq!(us("Bluetooth", 0, 0), "BT_CLR");
        assert_eq!(us("Bluetooth", 3, 4), "BT_SEL 4");
        assert_eq!(us("Output Selection", 0, 0), "OUT_TOG");
        assert_eq!(us("Bootloader", 0, 0), "Bootloader");
        assert_eq!(us("Reset", 0, 0), "Reset");
        assert_eq!(us("Caps Word", 0, 0), "CapsWord");
        assert_eq!(us("Key Repeat", 0, 0), "Repeat");
        assert_eq!(us("Mouse Key Press", 1, 0), "Mouse Key Press 1");
        assert_eq!(us("Underglow", 0, 0), "Underglow");
    }
}
