# Roadmap: Yaser + AI agents

This replaces the 1,000-developer roadmap (M0 to M6) in the build plan. The
team is now Yaser plus AI agents, so the goal is **a great everyday phone
first**, then growing toward the full vision over time.

Month 0 is December 2026. Dates are estimates; a phase ends when its **"done
when"** list is true, not when the calendar says so.

Progress is also kept in [`progress.json`](progress.json), which feeds the
live progress dashboard. When you change an item's status here, change it there
in the same pull request (CI checks the file is valid).

## The short version

| Phase | What it gives you | Needs a phone? | Rough timing |
|---|---|---|---|
| 0. Groundwork ✅ | Code skeleton, tests, build recipe, virtual phone | No | Done (Dec 2026) |
| 1. Phone day one | Know exactly what works on the real phone | Yes | 2 to 4 weeks after it arrives |
| 2. Our own base | Our system on the phone, with safe updates | Yes | Months 2 to 6 |
| 3. Usable every day | Calls, messages, data, battery, camera, key apps | Yes | Months 4 to 12 |
| 4. Our own shell | Our home screen, keyboard, lock screen, all swappable | Mostly no | Months 8 to 18 |
| 5. Standout features | Privacy dashboard, desktop mode, PC link, on-device AI | Partly | Months 12 to 24 |
| 6. Public beta | Others can install it | Yes | Months 20 to 30 |
| Later | The parts that need partners or money | Yes | When people or funding join |

Phases overlap: the agents can build the shell (phase 4) on the virtual phone
while phase 3 waits on hardware tests.

## Phase 0: Groundwork (no phone needed)

- Repository, Rust workspace, CI, contributor rules. *(done)*
- Role model and component manager (RFC-0001). *(done, RFC accepted)*
- A/B update logic, hardware probe, Arabic helpers. *(done, tested without hardware)*
- Image recipe for the virtual phone, SHIFTphone 8.1 and Fairphone 5. *(written)*
- First build of the virtual-phone image in CI. *(done 2026-12-05: builds with our services and the interim shell; booting it is the next check)*
- Boot the virtual phone automatically in CI and check our services start. *(done: `image/boot-test.sh`, boots in about a minute)*
- Switch the image from OpenRC to systemd, which the architecture assumes. *(done: boots with systemd, no failed services)*
- A first experiment with Smithay (the Rust toolkit for our future screen
  manager). *(started: `crates/shell` runs in a desktop window; next is
  running it on the virtual phone)*

**Done when:** CI is green; the virtual phone boots our image to the interim
shell with our services installed; RFC-0001 is accepted.
**Status: all met on 2026-12-06.** The weekly boot test checks it with a
screenshot. Running our own Smithay shell on the virtual phone moves to phase 4.

## Phase 1: Phone day one

Follow [the hardware checklist](hardware/phase0-checklist.md): test the stock
system with a Kuwaiti SIM, then LineageOS, then Nura, then our image.

**Done when:** every checklist line has a result, and we have answered the big
question: **do calls work over VoLTE in Kuwait on the mainline Linux path?** If
not, we use the Halium fallback (Android's hardware drivers under our system)
for calls, and keep mainline as the long-term goal.

## Phase 2: Our own base

- Our image on the phone, built by CI and signed with our key.
- Safe A/B updates over the internet (`phoneos-otad` using `phoneos-abupdate`
  and `qbootctl`), published from GitHub Releases.
- Read-only system partition. Privacy defaults: no telemetry, per-app network
  off switch.
- Arabic fonts, Arabic keyboard layout and right-to-left layouts working in the
  interim shell.

**Done when:** 20 updates in a row install over the air, and a deliberately
broken update rolls back by itself.

## Phase 3: Usable every day

- Calls, SMS and mobile data reliable on Zain, Ooredoo or stc.
- Battery: the phone sleeps properly; target under 10% loss overnight with no use.
- Camera good enough for everyday photos.
- Must-have Android apps through an Android container (Waydroid) with microG,
  turned on only if you choose ("compromise by choice").
- Encrypted backup to a computer or your own storage.

**Done when:** Yaser uses it as the main phone for 30 days in a row.

## Phase 4: Our own shell

- Our screen manager (compositor) in Rust with Smithay, replacing Phosh.
- Screens in QML: home and gestures, launcher, lock screen, notifications and
  quick settings, Arabic-English keyboard.
- The component manager runs these as swappable roles, with crash fallback.
- Screenshot tests in Arabic and English on every change.

**Progress:**

- 2026-12-06: the screen manager can take the real screen (graphics card,
  touch and keys through libseat, no root). It ships in the image as an
  opt-in session next to Phosh (`doas systemctl start phoneos-shell@user`),
  and the weekly boot test starts it and takes a screenshot.
- Our screen manager draws its own status bar (clock) and gesture handle. In
  Arabic the clock moves to the right and uses Arabic digits. Switching to it
  now also ends the Phosh session instead of leaving it running hidden.
- Touch reaches apps, and the bottom edge has phone gestures: swipe up to go
  home, swipe sideways for the previous or next app (mirrored in Arabic).
  One app on screen at a time, in the order they were opened.
- Home screen: a grid of the installed apps (from their .desktop files) with
  Arabic names joined and laid out right to left; tap to open. The boot test
  now plays a fake finger (swipe up, then tap) and checks both work.
- App icons on the home screen, from the installed icon themes (SVG and PNG).
- Home screen pages: apps that don't fit go on more pages; swipe sideways
  to turn the page (the next page comes in from the left in Arabic), with
  dots under the grid showing which page is on screen.
- 2026-12-08: the first QML screen, the lock screen. The phone starts locked,
  only the right PIN (checked by PAM) unlocks it, and a crashed lock screen
  keeps it locked.
- 2026-12-19: RFC-0002 says how roles are installed, chosen and started.
  The component manager now reads installed components, defaults and the
  user's choice from root-owned system folders only (whoever picks the lock
  screen could unlock the phone).
- 2026-12-20: the shell starts the lock screen through the component manager
  (the lock-screen role). If a lock screen the user picked keeps crashing,
  ours takes over after 3 tries; the phone stays locked throughout. The boot
  test checks it.
- 2026-12-22: notifications service. Apps send notifications the standard
  Linux way (freedesktop notifications over D-Bus); we keep the list, with
  Do Not Disturb (only urgent ones pop up).
- The notifications panel (QML): the list newest first, swipe one away or
  clear all, and a Do Not Disturb switch, in Arabic and English.
- The shell runs the panel as the notifications role (RFC-0003) and shows it
  when you swipe down from the status bar; a swipe up puts it away.
- 2026-12-25: new notifications pop up as a banner over apps (and over the
  home screen) for a few seconds; tapping one opens the panel. No pop-ups
  while locked, in Do Not Disturb (except urgent ones) or for low-urgency
  notifications.
- 2026-12-25: keyboard design (RFC-0004): the keyboard draws its keys in QML
  and tells the shell what was typed; the shell types it into the app, so
  Arabic works in every app. Arabic and English layouts, with Shift and a
  symbols page.
- The keyboard runs as the keyboard role: tap the end of the gesture bar
  (left in Arabic) to show it at the bottom; the app shrinks to fit above
  it, and keys type into the app.
- The keyboard opens by itself when a text field in an app is active, and
  goes away when the field is left (text-input-v3).
- Lock screens can use the standard ext-session-lock protocol (lock-screen
  interface 1.1), so swaylock and similar lock screens can fill the role;
  only the lock screen the shell started may use it.
- Our shell is the phone's session: it starts at boot for the phone's user
  and Phosh is no longer installed. The image keeps the everyday apps.
- Quick settings at the top of the notifications panel: Wi-Fi, mobile data,
  airplane mode and Do Not Disturb tiles and a brightness slider. Switches
  go to NetworkManager, brightness to logind; a tile is hidden when the
  phone has nothing behind it. The boot test switches Wi-Fi off and on.
- Our Settings app (QML): Wi-Fi networks (join with a password, forget,
  switch off) through NetworkManager, and the language (Arabic or English),
  which the shell applies to itself and every app at the next start.
- Change the PIN in Settings (RFC-0005): a small root service on the
  system bus changes only the caller's own PIN, after checking the current
  one, with digit rules and growing waits after wrong tries.
- Pick swappable parts in Settings (RFC-0006): each role with more than one
  installed component (today the lock screen: ours or swaylock) can be
  changed there; the lock screen and keyboard need the PIN.
- GNOME Settings removed from the image: our Settings app and quick
  settings replace it (one Settings icon on the home screen).
- The home screen is a swappable part (launcher role, RFC-0007): our QML
  launcher app shows the same grid and pages, and the shell shows it
  whenever no app is on screen, restarts it if it ends, and draws its own
  grid while there is none.

**Done when:** Phosh is gone; every role passes its test suite; the whole
interface mirrors correctly in Arabic.

## Phase 5: Standout features

In order: privacy dashboard and firewall, desktop mode over USB-C (if the phone
supports video out), PC integration (KDE Connect protocol), private on-device
AI assistant, profiles (work/personal), battery and repair care, scam
protection.

**Done when:** each feature has passed 2 weeks of daily use; the first four are
the minimum for the public beta.

## Phase 6: Public beta

- Install guide and installer, simple website, issue tracker, release notes.
- Monthly releases from then on.
- An outside security review if we can fund one.

**Done when:** 50 people outside the project use it and the crash and battery
numbers hold.

## Later: needs partners, people or money

These stay in the long-term vision but cannot be done by one person and AI
agents alone:

- Our own VoLTE/IMS stack accepted by operators (needs operator lab access).
- Tap-to-pay wallet with KNET and card networks (needs certification).
- Netflix-quality video (Widevine L1 licence).
- Android Auto-compatible car projection at scale.
- Our own reference phone (needs a hardware partner).

## How we work each week

- **Agents:** write code, tests and docs in small pull requests; review each
  other's work; keep CI green; build the image weekly.
- **Yaser:** picks priorities, approves sensitive changes (security, user data,
  boot and updates, interfaces), tests on the phone, and talks to people
  (SHIFT, operators, testers).
- **Every week:** a short written summary of what merged, what broke, what is next.
- **Every month (from phase 2):** a release you can install.

## Biggest risks

| Risk | What we do about it |
|---|---|
| Calls (VoLTE) do not work on mainline Linux in Kuwait | Test on day one; Halium fallback ready |
| No phone for a long time | Keep building on the virtual phone; phases 0 and 4 do not need one |
| Review becomes the bottleneck (one person) | Agents review agents; Yaser reviews only sensitive changes |
| Scope creep | A phase ends only when its "done when" list is true |
