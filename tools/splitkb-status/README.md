# splitkb-status

Status tools for **ZMK split keyboards** over Bluetooth LE on Linux:

- **Battery** of both halves, live (GATT notifications), in a tray icon and/or a **waybar** module
- **Low-battery alerts** (desktop notifications)
- **History** and remaining runtime estimate
- **Active layer** (needs the small `host_status` firmware module, see below)
- **Keymap viewer / backup** read from the keyboard through ZMK Studio (BLE)
- **Guided flashing** of both halves from GitHub Actions or a local build

Started as a Rust rewrite of [mh4x0f/zmkBATx](https://github.com/mh4x0f/zmkBATx) (Qt/C++).
Lives in this keyboard's zmk-config repo (`tools/splitkb-status`); build it from this directory.

## Requirements

- Linux with BlueZ. The keyboard must be paired (bonded).
- Rust ≥ 1.88 and `dbus-devel` (Fedora) / `libdbus-1-dev` (Debian) to build.
- For the tray: a StatusNotifierItem host (KDE, waybar `tray`, GNOME + AppIndicator…).
- For `flash`: `gh` (logged in) and `udisksctl`.

Firmware: battery levels of both halves need

```text
CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_PROXY=y
CONFIG_ZMK_SPLIT_BLE_CENTRAL_BATTERY_LEVEL_FETCHING=y
```

## Install

```bash
cargo install --path .
install -Dm644 assets/splitkb-status.desktop ~/.local/share/applications/splitkb-status.desktop
install -Dm644 assets/splitkb-status.png ~/.local/share/icons/hicolor/256x256/apps/splitkb-status.png
```

Autostart the monitor, e.g. niri (`~/.config/niri/config.kdl`):

```kdl
spawn-at-startup "splitkb-status"
```

## Commands

| Command | What it does |
|---|---|
| `splitkb-status` / `run [--no-tray]` | The monitor: owns the BLE link, tray icon, alerts, history, state socket. One instance at a time. |
| `once [--json]` | Print the current state (from the running monitor, else a direct read). |
| `waybar` | JSON stream for a waybar custom module (reads the monitor's socket). |
| `history` | Recorded points and runtime estimates. |
| `keymap show [--text] [--legend fr\|us] [--from FILE]` | View every layer of the **last saved** keymap (HTML or text). Doesn't touch the keyboard. |
| `keymap show --refresh [--via auto\|usb\|ble] [-y]` | Read the keymap from the keyboard first, then show it. |
| `keymap dump [DIR] [--via …] [-y]` | Read the keymap and write `keymap.json`, `keymap.html`, `keymap.txt` into DIR, e.g. your zmk-config repo. |
| `flash [left\|right\|both] [--local [DIR] \| --run ID \| --branch B] [-y]` | Guided flashing; see below. |

### waybar

```jsonc
"custom/splitkb": {
  "exec": "splitkb-status waybar",
  "return-type": "json",
  "restart-interval": 5
}
```

Text: `⌨ 72% 83%`, plus ` · <layer>` when a non-base layer is active (with the firmware module).
Classes: `normal`, `low`, `critical`, `searching`, `disconnected`, and `layer-N`.

```css
#custom-splitkb.low { color: #e5a50a; }
#custom-splitkb.critical { color: #e01b24; }
#custom-splitkb.layer-1, #custom-splitkb.layer-2 { font-weight: bold; }
```

### Keymap: prefer USB

Reading the keymap goes through ZMK Studio. Over **Bluetooth**, its large responses share the
radio with key reports and the firmware can **drop a key report**. A lost Shift release
leaves Shift stuck on the host until it is pressed again. So:

- reading the keyboard only happens on `--refresh` / `dump`, never from the tray or by default;
- `--via auto` (default) uses **USB** when the left half is plugged in (`studio-rpc-usb-uart`
  snippet; only ports with ZMK's USB id `1d50:615e` are ever opened);
- over Bluetooth it warns, asks for confirmation, and paces requests (250 ms apart).

USB access: if `/dev/ttyACM*` is not accessible, add a udev rule such as
`SUBSYSTEM=="tty", ATTRS{idVendor}=="1d50", ATTRS{idProduct}=="615e", TAG+="uaccess"`.

### Flashing

`splitkb-status flash` downloads the `firmware` artifact of the latest successful run of
`firmware_workflow` in `firmware_repo` (cached in `~/.cache/splitkb-status/firmware/<run>`).
Pass `--branch main` to ignore work branches, `--run ID` for a given run, or `--local` for files in
`firmware_local_dir`. It shows the files, asks for confirmation, then for each half:
*plug it in, double-press reset* → waits for the `NICENANO` drive → mounts it if needed → copies
the `.uf2` → waits for the reboot. Nothing runs by itself.

## Config

`~/.config/splitkb-status/config.toml` (all optional):

```toml
device = "DE:6F:B0:92:08:F0"   # default: first connected ZMK split keyboard
interval_secs = 180            # fallback full read; live values come from notifications
notifications = true
low_threshold = 20
critical_threshold = 10
history = true                 # ~/.local/share/splitkb-status/history.csv
keymap_legend = "fr"           # "us" or "fr" (AZERTY)
firmware_repo = "user/zmk-config"
firmware_workflow = "build.yml"
firmware_artifact = "firmware"
firmware_local_dir = "/path/to/zmk-config/.zmk/out"
```

## How it works

- **Battery**: ZMK exposes several *Battery Level* characteristics (0x2A19) in Battery services
  (0x180F). The central's has no *User Description* (0x2901); each peripheral's has one
  ("Peripheral 0"). A level of 0 is shown as unknown.
- **Layer**: the `host_status` ZMK module (in this repo: `../../modules/host_status`) adds service
  `7a4e0001-d5c3-4b6a-9f27-3c1e8b5d2a10`, characteristic `7a4e0002-…` (read + notify):
  `[version=1, highest layer index, active mask u32 LE, flags, layer name UTF-8…]`.
  Flags bit7 = Caps Word unknown (always set on ZMK v0.3).
- **Estimate**: least-squares fit of the levels since the last charge (a ≥5 point rise). It needs
  at least 2 hours of data and a 2-point drop.
- **Keymap**: ZMK Studio RPC over USB serial or BLE (read-only requests only), see `crates/zmk-studio`.

## License

MIT, like the original project.
