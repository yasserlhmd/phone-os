# RFC-0004: The keyboard role, interface 1

- Status: Proposed 2026-12-25. Merged under Yaser's standing merge rule; waiting for Yaser to confirm or change it.
- Author: Claude, for Yaser
- Date: 2026-12-25

## Summary

What a component must do to fill the `keyboard` role (RFC-0001): an
on-screen keyboard in Arabic and English. It draws the keys in its own
window and tells the shell what was typed through a pipe the shell gives
it. The shell types that into the app in front as ordinary key presses,
so every app works without changes.

## Why

Phase 4 needs our own Arabic-English keyboard, swappable like the lock
screen and the notifications panel. The usual Linux way (the
`input-method-v2` Wayland protocol) is not available to Qt programs, and
we want every screen in QML. A small pipe protocol keeps the component
simple and lets the shell stay in charge of what reaches apps.

## Proposal

### Interface `keyboard@1`

A component filling the role:

1. Is started by the shell from its manifest's `exec` (RFC-0002) when the
   session starts, and keeps running (restarted after 2 s; after 3 crashes
   in a row a chosen component is set aside and ours takes over).
2. Finds a writable pipe on the file descriptor named in the environment
   variable `PHONEOS_KEYBOARD_FD`. It writes one message per line, UTF-8:
   - `text <characters>`: type these characters (at most 64 bytes, no
     control characters).
   - `key <name>`: press a special key. Names: `BackSpace`, `Return`,
     `Tab`, `Left`, `Right`, `Up`, `Down`, `Delete`, `Escape`.
   - `hide`: the user asked to put the keyboard away.
   Unknown or malformed lines are ignored by the shell. (Our shell passes
   the pipe as standard output, so the variable is `1`; a component must
   then log to standard error only.)
3. Opens **one** normal Wayland window (`xdg_toplevel`). The shell knows
   it by process id, tells it its size (the screen width, and about 40% of
   the screen height), keeps it hidden, and shows it at the bottom of the
   screen, above the gesture area, when the keyboard is wanted. It never
   gets keyboard focus, so the app keeps its text field.

### When the keyboard shows

- Interface 1: a tap on the right end of the gesture bar shows or hides
  it; `hide` from the component hides it; going home hides it.
- Later (interface 1.1): shown and hidden automatically when an app's text
  field gets or loses focus (the `text-input-v3` protocol).

While it shows, the app in front is resized to the space above it.

### How the shell types

The shell gives each character it has to type a spare key code in a
keymap it builds as it goes (with Unicode key symbols, such as `U0628`
for ب), sends the keymap to the app when it changes, then presses and
releases that key. This is what the `wtype` tool does, and it works for
any character, Arabic included, in GTK and Qt apps.

### Our component

`phoneos-keyboard-screen` (QML): English (QWERTY) and Arabic layouts, a key to
switch between them, Shift, a numbers and symbols page (Arabic digits in
Arabic), Backspace, Space and Enter. Layouts live in Rust
(`crates/keyboard`, package `phoneos-keyboard`) so they can be tested.

### Shipped with the image

- Manifest `/usr/share/phoneos/components/org.phoneos.keyboard.toml`
  (`provides = ["role:keyboard@1"]`).
- Default in `/usr/share/phoneos/roles.toml`: `keyboard = "org.phoneos.keyboard"`.
- The session starts the shell with `--keyboard`.

## Privacy, security and Arabic/RTL

The keyboard sees everything the user types, passwords included
(RFC-0001 lists it as a role that "sees secrets"). Rules for every
component:

- Never write typed text to logs, to disk or to the network. (Word
  suggestions that learn would need their own RFC.)
- The lock screen keeps its own PIN pad; the keyboard is never shown while
  the phone is locked, and the shell ignores its pipe while locked.
- Only the process the shell started has the pipe, so no other program
  can type into apps this way.

A third-party keyboard is reviewed before a store lists it. The Arabic
layout mirrors the usual Arabic PC layout so people find letters where
they expect them; the keyboard window itself is laid out right-to-left in
Arabic.

## Alternatives

- **`input-method-v2` + `virtual-keyboard-v1`** (what Squeekboard on Phosh
  uses): standard, but needs a native Wayland client, not QML. A possible
  interface 2.
- **The shell draws the keyboard itself** (in Rust): not swappable, and a
  second way to draw screens.
- **D-Bus instead of a pipe**: any program on the session bus could then
  type into apps unless we add checks; the pipe is private by construction.

## Open questions

- Automatic show and hide with `text-input-v3` (next step after the first
  keyboard works).
- Word suggestions, swipe typing and voice input are later work.
