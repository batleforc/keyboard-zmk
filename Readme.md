# WeeboKey – ZMK firmware

ZMK configuration for a wireless **Lily58** (nice!nano v2 + nice!view) named *WeeboKey*.

- ZMK version: `v0.3` (latest stable release, see `config/west.yml`)
- Left half = central (USB / Bluetooth to the host, ZMK Studio enabled)
- Right half = peripheral

![Layout](image.png)

## Layers

| Layer | Access | Content |
| ----- | ------ | ------- |
| Base  | –                 | QWERTY |
| Lower | hold left thumb `LOWER`  | Bluetooth profiles, USB/BLE toggle, media, F-keys, symbols |
| Raise | hold right thumb `RAISE` | numbers, arrows, F-keys, `+ - = [ ] \` |

The full layout is documented in the comments of [`config/lily58.keymap`](config/lily58.keymap).
`config/keys_fr.h` provides French (AZERTY) keycodes (`FR_*`) for keys that differ from US.

## Build & flash

Builds run on GitHub Actions on every push (`.github/workflows/build.yml`, matrix in `build.yaml`).
With [Task](https://taskfile.dev) and the `gh` CLI:

```bash
task build              # trigger a CI build and wait for it
task dl-last-firmware   # download the latest successful build into weebokey-firmware/
task cp-left            # double-tap reset on the left half first
task cp-right           # double-tap reset on the right half first
```

If the halves won't pair together anymore, flash `task cp-reset` on **both** halves, then reflash left and right.
The mount point defaults to `/run/media/$USER/NICENANO` (override with `NICENANO=...`).

## Links

- ZMK user setup: <https://zmk.dev/docs/user-setup>
- ZMK Studio: <https://zmk.studio>
- Keymap editor: <https://nickcoutsos.github.io/keymap-editor/>

### Keycaps

- <https://fkcaps.com/custom/create/language> (DSA profile)
- KLP Lame keycaps: <https://github.com/braindefender/KLP-Lame-Keycaps/tree/master>

### Layout inspiration

- <https://ergol.org/claviers/compacts/>
- <https://bepo.fr/wiki/Accueil>
- <https://github.com/MajykOyster/Aurora-Lily58/blob/main/README.md>
- <https://keymapdb.com/?languages=French>
