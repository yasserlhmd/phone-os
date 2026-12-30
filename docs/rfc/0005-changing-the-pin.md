# RFC-0005: Changing the PIN

- Status: Proposed 2026-12-30. Built as option A with a 4-digit minimum under Yaser's standing merge rule, because the choice can be changed later. **Yaser has not reviewed this approach yet**; the minimum length and the helper are kept easy to change if he prefers another option.
- Author: Claude, for Yaser
- Date: 2026-12-30

## Summary

Let the person at the phone change their PIN in Settings. Today the PIN is
the user's Linux password: the lock screen checks it with PAM (`pam_unix`).
Changing it means writing `/etc/shadow`, which only root may do, so the
Settings app (running as the user) needs a narrow, safe way to ask for it.
This RFC proposes a tiny root service, `phoneos-pin`, on the system D-Bus
that does exactly one thing: change the calling user's own PIN after
checking the current one.

## Why

A phone needs "Change PIN" in Settings. Without it the only way is a
terminal and `passwd`. It is also the first piece of our own PIN handling
(the roadmap's "own PIN store" later builds on the same service).

## Proposal

### The service

- `phoneos-pin`, a small Rust program, root, started on demand by D-Bus
  (system bus activation, `SystemdService=phoneos-pin.service`), exits
  after 30 s idle.
- Bus name `org.phoneos.Pin1`, object `/org/phoneos/Pin1`, one method:

  `ChangePin(current: s, new: s) -> ()`

- It works only on the **caller's own account**: the uid comes from the
  bus (`GetConnectionUnixUser`), never from the arguments. Root and system
  users (uid < 1000) are refused.
- It checks `current` with PAM as that user (service file
  `/etc/pam.d/phoneos-pin`: `auth required pam_unix.so`), the same check
  the lock screen uses.
- Rules for `new`: 4 to 16 digits (Arabic-Indic digits are accepted and
  stored as Western digits, so either keypad works), not all the same
  digit, not a straight run (1234, 9876), not equal to `current`.
- It writes the new hash with `chpasswd -c SHA512` (from shadow), so we do
  not write `/etc/shadow` ourselves.
- Errors are D-Bus errors with fixed names the app turns into words:
  `org.phoneos.Pin1.Error.WrongPin`, `.TooWeak`, `.TooManyTries`,
  `.NotAllowed`, `.Failed`.

### Limits

- Wrong current PIN: the same growing waits as the lock screen (5 free
  tries, then 30 s, doubling up to 15 minutes), counted per uid in memory,
  plus a fixed 1 s delay on every wrong try. The service keeps running while a wait is on,
  so the count is not lost by idling out.
- Policy file `/usr/share/dbus-1/system.d/org.phoneos.Pin1.conf`: anyone
  may call `ChangePin`; nothing else is exposed. No polkit: the current PIN
  is the proof.

### The app

- Settings gets a "PIN" page: current PIN, new PIN, new PIN again, on our
  own number pad (Arabic or Western digits). The keyboard is not used, so
  the PIN never passes through the shell's typing path.
- On success: "PIN changed". The lock screen uses the new PIN at once
  (it already asks PAM each time).

### Tests

- Unit tests for the rules and the wait schedule.
- Boot test: change the PIN through the service (wrong current refused,
  weak refused, right one accepted), lock, unlock with the new PIN, change
  it back.

## Privacy, security and Arabic/RTL

- New root code, kept small (no network, one method, no files of its own).
- A stolen unlocked phone could change the PIN only with the current PIN,
  which is the same bar as today's `passwd`.
- PINs are never logged or stored by the app or service; only the hash in
  `/etc/shadow`, as today.
- Digits: both Arabic-Indic and Western are accepted, and the pad follows
  the language.

## Alternatives

- **B. Drive `passwd` from the app through a pseudo-terminal.** No new
  root code (passwd is already setuid), but it means parsing passwd's
  prompts, which differ between shadow and busybox and by language. Brittle
  and hard to give good error messages.
- **C. AccountsService (`SetPassword`).** Needs a polkit agent to ask for
  the password, which we do not have, and adds a large daemon.
- **D. PAM `chauthtok` from the app itself.** `pam_unix` as a normal user
  cannot write `/etc/shadow` on this system (no setuid update helper), so
  it fails.

## Open questions

- Keep PIN = Linux password, or later split them (own PIN store, so the
  account password can be long while the PIN is short)? This RFC keeps
  them the same, as now.
- Minimum length: 4 digits (common on phones) or 6?
