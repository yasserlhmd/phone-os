# RFC-0007: The launcher role, interface 1

- Status: Proposed 2027-01-01. Merged under Yaser's standing merge rule; **Yaser has not reviewed it yet.**
- Author: Claude, for Yaser
- Date: 2027-01-01

## Summary

What a component must do to fill the `launcher` role (RFC-0001): the home
screen that shows the apps and starts them. Today the shell draws the home
screen itself, in Rust. This RFC moves it into a component like the lock
screen, notifications and keyboard, and keeps the shell's own grid as the
fallback, so the phone always has a way to open apps.

## Why

RFC-0001 lists `launcher` as a swappable role, and the progress dashboard
still shows "Launcher still to move". A launcher is the part people most
often want to change, and a QML launcher is easier to grow (widgets,
search, folders) than one drawn by hand in the shell.

## Proposal

### Interface `launcher@1`

A component filling the role:

1. Is started by the shell from its manifest's `exec` (RFC-0002) when the
   session starts, and keeps running. If it ends, the shell starts it again
   after 2 seconds; after 3 crashes in a row a chosen component is set
   aside and the default takes over. If the default also keeps crashing,
   the shell draws **its own grid** again, so apps can always be opened.
2. Opens **one** normal Wayland window (`xdg_toplevel`). The shell
   recognises it by process id and shows it in the app area (between the
   status bar and the gesture area) **whenever no app is on screen**. It
   gets touches and the keyboard while shown. It is never listed among the
   open apps and the sideways swipe never switches to it.
3. Finds apps in the standard `.desktop` files and **starts them itself**,
   as the user, with the environment the shell gave it (Wayland display,
   session bus, language). The shell treats the new window as an app and
   shows it, as it does for any app.
4. Follows the language the shell gives it (`PHONEOS_LANG`, `LANG`):
   Arabic lays the grid out right to left.
5. If the session bus goes away, it exits, so the shell starts it again.

The shell keeps the gestures: swipe up from the bottom goes home (hides the
app and shows the launcher), the sideways swipe switches apps, and a swipe
down from the status bar opens the notifications panel over the launcher.

### Shipped with the image

- Our launcher, `phoneos-launcher`: a QML app with the same grid, pages,
  page dots and Arabic order as the shell's grid.
- Manifest `/usr/share/phoneos/components/org.phoneos.launcher.toml`
  (`provides = ["role:launcher@1"]`) and the default
  `launcher = "org.phoneos.launcher"`.
- The session starts the shell with `--launcher`. Without it, or while no
  launcher runs, the shell draws its own grid as today.
- The Settings "Swappable parts" page (RFC-0006) lists launchers once more
  than one is installed; the launcher does not see secrets, so no PIN.

## Privacy, security and Arabic/RTL

A launcher can start any program the user can, which gives it no more
power than the user already has. It does not see the PIN or other apps'
typing. It should not send the list of installed apps anywhere; a store
review checks that for third-party launchers. Arabic: right-to-left grid
and Arabic names, like today.

## Alternatives

- **Keep the home screen in the shell.** Works, but it can't be swapped,
  and every new home feature has to be drawn by hand.
- **The launcher asks the shell to start apps** (over D-Bus or a Wayland
  protocol). Keeps app starting in one place, but adds an interface for no
  gain now: the launcher runs as the user anyway. Interface 2 may add it
  if the shell needs to know which app a window belongs to.
- **`wlr-layer-shell`** for the launcher window, like other Linux phones.
  Qt has no built-in support, the same reason as for the panel (RFC-0003).

## Open questions

- Should a tap on home while already at home send the launcher back to its
  first page? (Interface 1.1: a D-Bus signal from the shell.)
- Widgets on the home screen: a later interface version.
