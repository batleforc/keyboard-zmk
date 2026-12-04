//! HID usage decoding for `&kp`-style parameters.
//!
//! ZMK encodes a key parameter as a 32-bit value:
//! `(implicit_mods << 24) | (usage_page << 16) | usage_id`
//! (see `dt-bindings/zmk/hid_usage_pages.h` and `dt-bindings/zmk/modifiers.h`).
//! A page of `0` is treated as the keyboard page (0x07), as ZMK does.

use crate::Legend;
use crate::fr_data::FR_KEYS;

pub const PAGE_KEYBOARD: u8 = 0x07;
pub const PAGE_CONSUMER: u8 = 0x0C;

pub const MOD_LCTL: u8 = 0x01;
pub const MOD_LSFT: u8 = 0x02;
pub const MOD_LALT: u8 = 0x04;
pub const MOD_LGUI: u8 = 0x08;
pub const MOD_RCTL: u8 = 0x10;
pub const MOD_RSFT: u8 = 0x20;
pub const MOD_RALT: u8 = 0x40;
pub const MOD_RGUI: u8 = 0x80;

/// A decoded ZMK key parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub mods: u8,
    pub page: u8,
    pub id: u16,
}

impl Usage {
    pub fn decode(v: u32) -> Self {
        let page = ((v >> 16) & 0xFF) as u8;
        Usage {
            mods: (v >> 24) as u8,
            page: if page == 0 { PAGE_KEYBOARD } else { page },
            id: (v & 0xFFFF) as u16,
        }
    }
}

/// Short name of a keyboard-page usage as printed on a US keycap, plus the
/// shifted US character when the key has one.
fn keyboard_us(id: u16) -> Option<(&'static str, Option<&'static str>)> {
    const LETTERS: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    const DIGITS: [(&str, &str); 10] = [
        ("1", "!"),
        ("2", "@"),
        ("3", "#"),
        ("4", "$"),
        ("5", "%"),
        ("6", "^"),
        ("7", "&"),
        ("8", "*"),
        ("9", "("),
        ("0", ")"),
    ];
    const F13_24: [&str; 12] = [
        "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
    ];
    const F1_12: [&str; 12] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ];
    const KP1_9: [&str; 9] = [
        "KP1", "KP2", "KP3", "KP4", "KP5", "KP6", "KP7", "KP8", "KP9",
    ];
    let r = match id {
        0x04..=0x1D => (LETTERS[(id - 0x04) as usize], None),
        0x1E..=0x27 => {
            let (a, b) = DIGITS[(id - 0x1E) as usize];
            (a, Some(b))
        }
        0x28 => ("Enter", None),
        0x29 => ("Esc", None),
        0x2A => ("Bksp", None),
        0x2B => ("Tab", None),
        0x2C => ("Space", None),
        0x2D => ("-", Some("_")),
        0x2E => ("=", Some("+")),
        0x2F => ("[", Some("{")),
        0x30 => ("]", Some("}")),
        0x31 => ("\\", Some("|")),
        0x32 => ("NUHS", Some("~")),
        0x33 => (";", Some(":")),
        0x34 => ("'", Some("\"")),
        0x35 => ("`", Some("~")),
        0x36 => (",", Some("<")),
        0x37 => (".", Some(">")),
        0x38 => ("/", Some("?")),
        0x39 => ("Caps", None),
        0x3A..=0x45 => (F1_12[(id - 0x3A) as usize], None),
        0x46 => ("PrtSc", None),
        0x47 => ("ScrLk", None),
        0x48 => ("Pause", None),
        0x49 => ("Ins", None),
        0x4A => ("Home", None),
        0x4B => ("PgUp", None),
        0x4C => ("Del", None),
        0x4D => ("End", None),
        0x4E => ("PgDn", None),
        0x4F => ("→", None),
        0x50 => ("←", None),
        0x51 => ("↓", None),
        0x52 => ("↑", None),
        0x53 => ("NumLk", None),
        0x54 => ("KP/", None),
        0x55 => ("KP*", None),
        0x56 => ("KP-", None),
        0x57 => ("KP+", None),
        0x58 => ("KPEnt", None),
        0x59..=0x61 => (KP1_9[(id - 0x59) as usize], None),
        0x62 => ("KP0", None),
        0x63 => ("KP.", None),
        0x64 => ("NUBS", Some("|")),
        0x65 => ("Menu", None),
        0x66 => ("Power", None),
        0x67 => ("KP=", None),
        0x68..=0x73 => (F13_24[(id - 0x68) as usize], None),
        0x74 => ("Exec", None),
        0x75 => ("Help", None),
        0x76 => ("Menu", None),
        0x77 => ("Select", None),
        0x78 => ("Stop", None),
        0x79 => ("Again", None),
        0x7A => ("Undo", None),
        0x7B => ("Cut", None),
        0x7C => ("Copy", None),
        0x7D => ("Paste", None),
        0x7E => ("Find", None),
        0x7F => ("Mute", None),
        0x80 => ("Vol+", None),
        0x81 => ("Vol-", None),
        0x85 => ("KP,", None),
        0x87 => ("Int1", None),
        0x88 => ("Int2", None),
        0x89 => ("Int3", None),
        0x8A => ("Int4", None),
        0x8B => ("Int5", None),
        0x90 => ("Lang1", None),
        0x91 => ("Lang2", None),
        0x9A => ("SysReq", None),
        0xE0 => ("LCtrl", None),
        0xE1 => ("LShift", None),
        0xE2 => ("LAlt", None),
        0xE3 => ("LGui", None),
        0xE4 => ("RCtrl", None),
        0xE5 => ("RShift", None),
        0xE6 => ("RAlt", None),
        0xE7 => ("RGui", None),
        _ => return None,
    };
    Some(r)
}

fn consumer_name(id: u16) -> Option<&'static str> {
    Some(match id {
        0x30 => "Power",
        0x32 => "Sleep",
        0x6F => "Bri+",
        0x70 => "Bri-",
        0xB0 => "Play",
        0xB1 => "Pause",
        0xB2 => "Rec",
        0xB3 => "FF",
        0xB4 => "Rew",
        0xB5 => "Next",
        0xB6 => "Prev",
        0xB7 => "Stop",
        0xB8 => "Eject",
        0xCD => "Play/Pause",
        0xE2 => "Mute",
        0xE9 => "Vol+",
        0xEA => "Vol-",
        0x183 => "Media",
        0x18A => "Mail",
        0x192 => "Calc",
        0x194 => "Files",
        0x221 => "Search",
        0x223 => "Home",
        0x224 => "Back",
        0x225 => "Fwd",
        0x226 => "Stop",
        0x227 => "Refresh",
        0x22A => "Bookmarks",
        _ => return None,
    })
}

/// Modifier prefix names, in ZMK bit order.
const MOD_NAMES: [(u8, &str); 8] = [
    (MOD_LCTL, "LC"),
    (MOD_LSFT, "LS"),
    (MOD_LALT, "LA"),
    (MOD_LGUI, "LG"),
    (MOD_RCTL, "RC"),
    (MOD_RSFT, "RS"),
    (MOD_RALT, "RA"),
    (MOD_RGUI, "RG"),
];

fn wrap_mods(mods: u8, inner: String) -> String {
    let mut s = inner;
    for (bit, name) in MOD_NAMES.iter().rev() {
        if mods & bit != 0 {
            s = format!("{name}({s})");
        }
    }
    s
}

const SHIFTS: u8 = MOD_LSFT | MOD_RSFT;

fn fr_lookup(mods: u8, id: u16) -> Option<&'static str> {
    // Treat right shift like left shift, the header only uses LS().
    let norm = if mods & MOD_RSFT != 0 {
        (mods & !MOD_RSFT) | MOD_LSFT
    } else {
        mods
    };
    FR_KEYS
        .iter()
        .find(|(_, m, u, _)| *m == norm && *u == id)
        .map(|(c, ..)| *c)
}

fn upper_if_letter(s: &str) -> String {
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        // Keycaps print plain letters in upper case; accented letters
        // (é, è, ç, à, ù) and µ are printed as-is on AZERTY.
        (Some(c), None) if c.is_ascii_lowercase() => c.to_ascii_uppercase().to_string(),
        _ => s.to_string(),
    }
}

/// Label of a keyboard-page usage with the given implicit modifiers.
fn keyboard_label(mods: u8, id: u16, legend: Legend) -> String {
    let us = keyboard_us(id);
    if legend == Legend::Fr {
        if id == 0xE6 && mods == 0 {
            return "AltGr".to_string();
        }
        // Exact match including implicit modifiers (e.g. RA(N0) = "@").
        if let Some(c) = fr_lookup(mods, id) {
            return upper_if_letter(c);
        }
        // Base key on the AZERTY layout, with remaining modifiers as prefix.
        if let Some(c) = fr_lookup(0, id) {
            return wrap_mods(mods, upper_if_letter(c));
        }
    } else if mods & SHIFTS != 0
        && mods & !SHIFTS == 0
        && let Some((_, Some(shifted))) = us
    {
        return shifted.to_string();
    }
    let base = match us {
        Some((name, _)) => name.to_string(),
        None => format!("0x{id:02X}"),
    };
    wrap_mods(mods, base)
}

/// Human label for a ZMK key parameter (`&kp`, `&mt` tap, `&lt` tap, `&sk`...).
pub fn usage_label(v: u32, legend: Legend) -> String {
    let u = Usage::decode(v);
    match u.page {
        PAGE_KEYBOARD => keyboard_label(u.mods, u.id, legend),
        PAGE_CONSUMER => {
            let base = consumer_name(u.id)
                .map(str::to_string)
                .unwrap_or_else(|| format!("C_0x{:03X}", u.id));
            wrap_mods(u.mods, base)
        }
        p => wrap_mods(u.mods, format!("0x{p:02X}:0x{:04X}", u.id)),
    }
}

/// Label for a modifier parameter of `&mt` (which is given as a key usage,
/// e.g. `LSHFT`), shortened for the hold part.
pub fn hold_mod_label(v: u32, legend: Legend) -> String {
    let u = Usage::decode(v);
    if u.page == PAGE_KEYBOARD && (0xE0..=0xE7).contains(&u.id) {
        let names = [
            "Ctrl", "Shift", "Alt", "Gui", "RCtrl", "RShift", "RAlt", "RGui",
        ];
        if u.mods == 0 {
            return names[(u.id - 0xE0) as usize].to_string();
        }
    }
    usage_label(v, legend)
}
