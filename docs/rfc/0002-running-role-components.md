# RFC-0002: Running role components, starting with the lock screen

- Status: Accepted 2026-12-22 by Yaser (code in `crates/compd/src/load.rs` and `crates/shell/src/lock.rs`)
- Author: Claude, for Yaser
- Date: 2026-12-19

## Summary

RFC-0001 says which component fills each role. This RFC says how the system
finds the installed components, where the default and the user's choice are
written down, and how the shell starts the component that fills a role. The
lock screen is the first role to use it: today the shell is told
`--lock-command phoneos-lockscreen`; after this, it asks the component
manager which lock screen to start, and falls back to ours if a chosen one
keeps crashing.

## Why

Phase 4 needs "roles run as swappable components with crash fallback". The
component manager (`phoneos-compd`) can already decide, but nothing tells it
what is installed or how to run what it picked. Every later role (keyboard,
notifications, launcher) needs the same three things, so we settle them once.

## Proposal

### 1. A manifest can say how to start the component

One new, optional manifest field:

```toml
id = "org.phoneos.lockscreen"
name = "phone-os lock screen"
version = "0.1.0"
provides = ["role:lock-screen@1"]
exec = ["/usr/bin/phoneos-lockscreen"]   # new: program and its arguments
```

- `exec` is a list: the first entry is the program (an absolute path), the
  rest are its arguments. No shell is involved, so spaces and quotes are safe.
- It is optional because some roles are not programs (a theme is files only).
  A role that must be started (the lock screen) refuses a component without it.

### 2. Where things live

| What | Where | Who can write it |
|---|---|---|
| Component manifests | `/usr/share/phoneos/components/*.toml` | root only (installed by packages) |
| Default per role | `/usr/share/phoneos/roles.toml`, table `[defaults]` | root only (our base image) |
| User's choice per role | `/etc/phoneos/roles.toml`, table `[chosen]` | root only (later: the settings app through a privileged helper) |

Example `roles.toml`:

```toml
[defaults]
lock-screen = "org.phoneos.lockscreen"
```

The same file format is used for both: `[defaults]` and `[chosen]` each map
a role id to a component id. Unknown roles and unknown tables are errors, so
typos are caught. A choice that is not installed or does not fit the system's
interface version is ignored (logged), and the default is used.

### 3. The shell starts the active component

- The shell declares which interface version it offers for each role it
  hosts. For now: `lock-screen` version `1.0`.
- `phoneos-shell --lock` locks the phone with whatever component is active for
  `lock-screen`. `--lock-command <program>` stays, for development only, and
  wins over the role.
- **Crash fallback**: each time the lock screen ends without unlocking, the
  shell records a crash. After 3 in a row a chosen component is set aside and
  the default takes over (RFC-0001). A right PIN resets the count. The phone
  stays locked the whole time. Being set aside is not yet saved across
  restarts of the shell.

### 4. Lock-screen interface, version 1

What a lock screen component must do to fill `lock-screen@1`:

1. Open one full-screen window (a normal Wayland `xdg_toplevel`). The shell
   recognises it by process id, keeps it on top and gives it all input.
2. Check the PIN itself through PAM service `phoneos-lock`.
3. Exit with status 0 **only** after a right PIN. Any other ending (crash,
   other exit code, closed window) keeps the phone locked, and the shell
   starts the lock screen again.

### 4a. Lock-screen interface 1.1: ext-session-lock

Version 1.1 adds the standard `ext-session-lock-v1` Wayland protocol, so lock
screens made for other Linux systems (swaylock, gtklock, ...) can fill the
role. A component that provides `lock-screen@1.1` may, instead of step 1,
lock the session with `ext-session-lock-v1` and show a lock surface:

- Only the lock screen program the shell started can see the protocol (the
  shell compares the client's process id, read when it connected, with the
  program it started). No other app can lock or unlock.
- While locked, the shell draws only that lock surface and sends it all
  input.
- `unlock_and_destroy` from that program unlocks, the same as ending with
  status 0. Ending any other way, or the lock surface going away, keeps the
  phone locked and the shell starts the lock screen again (fail closed, as
  in version 1).

Version 1 components keep working unchanged (same major version). The image
ships swaylock with a manifest (`org.swaywm.swaylock`, not the default) that
can be picked in `/etc/phoneos/roles.toml`; the boot test does that.

## Privacy, security and Arabic/RTL

- The lock screen sees the PIN, so whoever can pick it can unlock the phone
  (a "lock screen" that just exits 0 would unlock at once). That is why
  manifests, defaults and choices are read **only** from root-owned system
  folders, never from the user's home folder or `XDG_CONFIG_HOME`. The shell
  ignores these files if they are writable by anyone other than root.
- RFC-0001 already says secret-seeing roles get a hand security review before
  they can be listed in a store.
- No network, no data collected. Arabic/RTL is unchanged: each component
  still follows `phoneos-locale`.

## Alternatives

- **Systemd units per component** (`phoneos-lock@<id>.service`). Clean for
  long-running roles, but the lock screen's exit code is the unlock signal
  and the shell must own that process. We may use units for roles like
  notifications later; `exec` does not rule that out.
- **`.desktop` files with `Exec=`**. Familiar, but their `Exec` has its own
  quoting and field codes, and they carry no role or version.
- **User-level choice file.** Rejected for secret-seeing roles (see above).

## Open questions

- How the settings app writes `/etc/phoneos/roles.toml` (a small privileged
  helper over D-Bus, checked with polkit) — its own RFC when we build settings.
- Whether "set aside after crashes" should be saved across reboots.
