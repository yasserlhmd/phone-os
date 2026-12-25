# Architecture

The OS is built from small parts that each do one job and talk only through
published, versioned interfaces. Anyone can replace a part if the replacement
passes the same tests. Users get one polished default and can make safe
choices from there.

## Layers

Each layer only calls the layer below it. Nothing skips a layer.

```
 Apps (native, Linux desktop apps via Flatpak, Android apps via a container, web apps)
 ────────────────────────────────────────────────────────────────────────────
 App platform: permissions broker, app store client, notifications API
 ────────────────────────────────────────────────────────────────────────────
 Roles (swappable): phone shell, launcher, keyboard, lock screen, notifications,
                    dialer, messages, web view, assistant, theme
 ────────────────────────────────────────────────────────────────────────────
 Our system services (Rust): component manager, updater, power, privacy, ...
 ────────────────────────────────────────────────────────────────────────────
 Upstream we keep: systemd, PipeWire, ModemManager, NetworkManager, Mesa, Qt
 ────────────────────────────────────────────────────────────────────────────
 Linux kernel (mainline, from Nura's SHIFTphone 8 / Fairphone 5 packages)
 ────────────────────────────────────────────────────────────────────────────
 Hardware: SHIFTphone 8.1 or Fairphone 5 (Qualcomm QCM6490), or the virtual phone
```

## Our crates today (phase 0)

| Crate | One job | Talks to | Phase it becomes real |
|---|---|---|---|
| `phoneos-roles` | Defines roles, interface versions and component manifests (RFC-0001) | used by everything | now |
| `phoneos-compd` | Decides which component fills each role; crash fallback; rollback | reads manifests; later runs as a service over D-Bus | phase 4 (service) |
| `phoneos-abupdate` | A/B update decisions: spare slot, trial boot, rollback | bootloader through the `BootControl` trait (`qbootctl` on the phones) | phase 2 |
| `phoneos-hwprobe` | Reports what hardware Linux sees, as text or JSON | reads `/sys` and `/proc` only | phase 1 (first day with a phone) |
| `phoneos-locale` | Arabic/RTL rules: text direction, digits, regional defaults | used by every screen and the setup wizard | now |
| `phoneos-shell` | **Experiment.** Our future screen manager (Wayland compositor) on Smithay; apps fill the screen between status bar and gesture area | Wayland apps; runs in a desktop window or on the real screen (opt-in session in the image) | phase 4 |
| `phoneos-notifications` | Notifications service: apps send notifications over the standard freedesktop D-Bus interface; keeps the list the panel shows, with Do Not Disturb | apps over D-Bus; later the notifications panel (QML) | phase 4 |
| `phoneos-notification-panel` | The notifications and quick settings panel (QML), with the notifications service running inside it | the shell shows it; apps over D-Bus | phase 4 |
| `phoneos-keyboard` | On-screen keyboard parts with no screen: Arabic and English layouts, the messages the keyboard sends the shell, and the keymap the shell types any character with (RFC-0004) | the keyboard (QML) and the shell | phase 4 |
| `phoneos-keyboard-screen` | The on-screen keyboard (QML) in Arabic and English; writes what was typed to the shell's pipe (RFC-0004) | the shell shows it and types for it | phase 4 |

Crates we expect to add, each through a small RFC:

- `phoneos-shell` grows from experiment into our phone shell, with screens in QML (phase 4).
- `phoneos-keyboard`: Arabic-English on-screen keyboard (phase 4).
- `phoneos-privacyd`: per-app network firewall and the privacy dashboard's data (phase 5).
- `phoneos-powerd`: suspend-first power policy and app freezer (phase 3).
- `phoneos-otad`: downloads, verifies and applies signed updates using `phoneos-abupdate` (phase 2).

## Rules that keep it modular

1. **One job per crate and per service.** A crash in one never takes down another.
2. **Interfaces are the product.** Services talk over D-Bus or Varlink with a
   versioned interface file. Screens use Wayland protocols. Interfaces are
   `stable`, `beta` or `private`; only `stable` ones may be used by third parties.
3. **Base system is read-only.** The system is updated as a whole into the spare
   A/B slot, so a bad update is undone by rebooting.
4. **Everything outside the base is sandboxed** and only gets the permissions
   the user grants.
5. **Rust by default**; C only in the kernel and in upstream projects we keep.

## Build

- `cargo` builds our crates. CI checks them for x86 and for the phone's arm64 + musl.
- `image/build.sh` builds a full system with Nura's `pmbootstrap`, from Nura's
  recipes plus ours in `image/packages`. Targets are in `image/targets`.
- Later (phase 2) we move to a signed, read-only, A/B image. The candidate tool
  is `mkosi`; this needs an RFC once the phone basics work.
