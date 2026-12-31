# RFC-0006: Picking swappable parts in Settings

- Status: Proposed 2026-12-31. Built under Yaser's standing merge rule. **Yaser has not reviewed this approach yet.** It follows the direction RFC-0002 (accepted) already set: "the settings app through a privileged helper".
- Author: Claude, for Yaser
- Date: 2026-12-31

## Summary

Let the person at the phone pick which installed component fills a role
(for example our lock screen or swaylock) from the Settings app. The
choice lives in `/etc/phoneos/roles.toml` (`[chosen]`), which only root
may write (RFC-0002), so Settings asks the existing root helper from
RFC-0005 to write it. Changing a role that sees secrets (lock screen,
keyboard) needs the current PIN.

## Why

RFC-0001 promises that every role can be swapped. Today that takes a root
shell and a text editor. Settings is where a person expects to do it.

## Proposal

### The helper

The `phoneos-pin` service (RFC-0005) gets a second interface on the same
bus name, so no new root program is added:

- Bus name `org.phoneos.Pin1`, object `/org/phoneos/Parts1`, interface
  `org.phoneos.Parts1`, one method:

  `Choose(role: s, component: s, pin: s) -> ()`

- Callers: people's accounts only (uid >= 1000, taken from the bus, as in
  RFC-0005). Root and system accounts are refused.
- `component` must be an installed manifest in the root-owned
  `/usr/share/phoneos/components` that provides `role`. Nothing else can
  be picked, so a choice can only name software a package installed.
- **Roles that see secrets** (`lock-screen`, `keyboard`; see
  `Role::sees_secrets`) need `pin` to be the caller's current PIN, checked
  with PAM like a PIN change, with the same wait after wrong tries (the
  two share one count). Whoever picks the lock screen can unlock the
  phone (RFC-0002), so a stolen, unlocked phone must not be able to swap
  it without the PIN. Other roles ignore `pin`.
- Picking the default removes the role's line, so the default applies
  again. Lines for other roles are kept.
- The file is written whole to a temporary file next to it (root, mode
  644) and renamed over the old one, so the shell never reads half a file.
- Errors (fixed names, prefix `org.phoneos.Pin1.Error`): `WrongPin`,
  `TooManyTries`, `NotAllowed`, `NotFound` (no such component for that
  role), `Failed`.

The shell reads the choice when it next starts the role. For the lock
screen that is the next time the phone locks.

### The Settings page

"Parts" on the Settings home page lists each role that has more than one
installed component, with the components to choose from and the current
one marked. Picking one for a secret-seeing role first asks for the PIN on
the same number pad as the PIN page. Settings reads the manifests and both
roles files itself (they are readable by everyone); only writing goes
through the helper.

## Privacy, security and Arabic/RTL

- No new root program, one new method. D-Bus policy allows only
  `ChangePin` and `Choose` to be called.
- The PIN check for secret-seeing roles and the root-only component folder
  together mean an app running as the user cannot quietly swap the lock
  screen or keyboard for one that leaks the PIN.
- Component names come from manifests; they are shown as written (names
  are not translated yet). The page follows the app's direction.

## Alternatives

- **polkit** (RFC-0002 suggested it). It needs an authentication agent
  that shows a password prompt; we have none in our shell yet, and our own
  number pad already does that job. We can move to polkit later without
  changing the Settings page.
- **A separate helper** (`phoneos-parts`). Cleaner name, but a second root
  program to audit. The helper can be renamed later.
- **PIN for every role.** Simpler rule, but asking for the PIN to change
  the notification panel adds friction for no safety.

## Open questions

- Rename the helper to something broader (`phoneos-settings-helper`) once
  it does more than two things.
- Whether picking a lock screen should lock the phone at once to try it.
