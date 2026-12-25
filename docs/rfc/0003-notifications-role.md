# RFC-0003: The notifications role, interface 1

- Status: Proposed 2026-12-22, pop-ups added 2026-12-25 (interface 1.1). Merged under Yaser's standing merge rule; waiting for Yaser to confirm or change it.
- Author: Claude, for Yaser
- Date: 2026-12-22

## Summary

What a component must do to fill the `notifications` role (RFC-0001), and
how the shell shows it. Our component is `phoneos-notification-panel`: a
QML panel with the notifications service inside. The user pulls it down
from the status bar and pushes it away with a swipe up from the bottom.

## Why

Phase 4 needs notifications and quick settings as a swappable role, like
the lock screen (RFC-0002). Writing down the contract now means another
panel could replace ours later without changing the shell.

## Proposal

### Interface `notifications@1`

A component filling the role:

1. Is started by the shell from its manifest's `exec` (RFC-0002) when the
   session starts, and keeps running. If it ends, the shell starts it again
   after 2 seconds; after 3 crashes in a row a chosen component is set
   aside and ours takes over.
2. Owns the D-Bus name `org.freedesktop.Notifications` on the user's session
   bus and implements the freedesktop Desktop Notifications Specification
   1.2. That is the interface every Linux app already uses, so apps need no
   changes.
3. Opens **one** normal Wayland window (`xdg_toplevel`). The shell
   recognises it by process id, keeps it **hidden**, and shows it in the
   app area only while the panel is pulled down. It gets the keyboard
   while shown.
4. If the session bus goes away, it exits, so the shell starts it again on
   the new bus.

### Shell gestures

- Swipe down starting on the status bar: show the panel (not while locked).
- Tap on the pop-up: show the panel. The shell keeps that touch; the pop-up
  window itself gets no touches.
- Swipe up from the bottom edge while the panel shows: hide it and go home.
  A sideways swipe on the bottom edge only hides it.

### Privacy rules for every component

- Text from apps is shown as plain text, never as HTML.
- Notification text is never written to logs or to disk.
- While the phone is locked, the panel cannot be opened and no pop-up shows.
  (Showing safe previews on the lock screen is future work.)
- Pop-ups follow Do Not Disturb (only critical ones show) and low-urgency
  notifications never pop up.

### Shipped with the image

- Manifest `/usr/share/phoneos/components/org.phoneos.notifications.toml`
  (`provides = ["role:notifications@1"]`).
- Default in `/usr/share/phoneos/roles.toml`: `notifications = "org.phoneos.notifications"`.
- The session starts the shell with `--notifications`.

## Privacy, security and Arabic/RTL

Notifications carry private text (messages, codes). The rules above keep it
on screen only. The role is not one that "sees secrets" in RFC-0001's sense
(it never gets the PIN or keyboard input from other apps), so it does not
need the stricter sandbox, but a third-party panel would still be reviewed
before a store lists it. The panel mirrors in Arabic and uses Arabic digits.

## Alternatives

- **The shell draws notifications itself** (in Rust, like the status bar).
  Simpler at first, but then the panel is not swappable and every screen
  would be drawn two different ways.
- **The `wlr-layer-shell` protocol** for the panel window. It is the usual
  way on Linux phones, but Qt has no built-in support. We may move to it in
  interface version 2.

## Open questions

- Pop-ups are told apart from the panel by order (the second window). That
  is simple but relies on the component; layer-shell in interface 2 would
  name each surface's role properly.
- Swiping a pop-up away, and actions (Reply, Snooze) on it, are future work.
- More quick settings (Wi-Fi, mobile data, flight mode, brightness) need
  NetworkManager and ModemManager, so they come after phase 1 hardware
  tests.
