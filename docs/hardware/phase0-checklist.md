# Phase-0 hardware checklist

What to test the day a SHIFTphone 8.1 (or Fairphone 5) arrives, in order.
Each step builds on the one before, so do not skip ahead. Copy this file into
a GitHub issue called "Phase-0 results: <phone>" and fill in the Result column.

Results: ✅ works · ⚠️ partly · ❌ does not work · ⏭ skipped (say why)

**Do not share your IMEI, phone number or SIM numbers in the issue.**

## Before you buy

| # | Check | Result | Notes |
|---|---|---|---|
| B1 | SHIFT (or Fairphone) ships to Kuwait, or a forwarding service is arranged | | |
| B2 | The phone's LTE bands cover Kuwait: B3, B7, B20 at least; 5G n78 is a bonus | | |
| B3 | Stock firmware and recovery instructions are available to download (so we can always go back) | | |

## A. Stock system first (as it came out of the box)

This gives us the baseline: what the hardware can do with the maker's software.

| # | Check | Result | Notes |
|---|---|---|---|
| A1 | Note the model, the system version and the security patch date (Settings > About) | | |
| A2 | Insert a Kuwaiti SIM. Note the operator (Zain, Ooredoo or stc) | | |
| A3 | Make and receive a call. Does the status bar show VoLTE / 4G calling? | | |
| A4 | Call quality both ways, 2 minutes | | |
| A5 | Send and receive SMS | | |
| A6 | Mobile data works; run a speed test | | |
| A7 | Wi-Fi calling (if the operator offers it) | | |
| A8 | Repeat A3 to A6 with a SIM from another operator, if you can borrow one | | |
| A9 | Emergency calls: **do not dial 112 to test.** Ask the operator whether the phone is on their approved list | | |
| A10 | USB-C video: plug in a USB-C to HDMI adapter and a screen. Does a picture appear? | | |
| A11 | Battery baseline: charge to 100%, leave idle overnight on Wi-Fi with the SIM in. Note % lost and hours | | |
| A12 | Take 5 reference photos (daylight, indoors, night, close-up, selfie) to compare later | | |
| A13 | Bluetooth headphones and a car (if available) | | |
| A14 | GPS: open a map outside; how long until it finds you? | | |

## B. Get ready to replace the system

| # | Check | Result | Notes |
|---|---|---|---|
| B4 | Back up anything you care about. **The next step erases the phone** | | |
| B5 | Download the stock firmware and test that the restore tool sees the phone | | |
| B6 | Enable Developer options > OEM unlocking | | |
| B7 | Install `fastboot` on the computer; `fastboot devices` shows the phone in fastboot mode | | |
| B8 | Unlock the bootloader: `fastboot flashing unlock`, confirm on the phone | | |

## C. LineageOS (a second Android-based reference)

LineageOS has official builds for the SHIFTphone 8 ("otter"). This tells us if
VoLTE works with open-source Android parts, which is what the Halium fallback uses.

| # | Check | Result | Notes |
|---|---|---|---|
| C1 | Install LineageOS following the official otter guide | | |
| C2 | Calls with VoLTE (as A3) | | |
| C3 | SMS and data (as A5, A6) | | |

## D. Nura (mainline Linux), unchanged

| # | Check | Result | Notes |
|---|---|---|---|
| D1 | Install the official Nura image for shift-otter (or fairphone-fp5) | | |
| D2 | It boots to the shell; touch works | | |
| D3 | Copy `phoneos-hwprobe` onto the phone and run `phoneos-hwprobe --json`. Attach the output to the issue | | |
| D4 | Wi-Fi connects | | |
| D5 | Mobile data | | |
| D6 | SMS | | |
| D7 | Calls: install and try `81voltd` for VoLTE; note exactly what happens | | |
| D8 | Audio: speaker, earpiece, microphone, headphones | | |
| D9 | Camera: does any camera app show a picture? | | |
| D10 | Suspend: screen off for 10 minutes. Does it wake for a call? Battery % lost? | | |
| D11 | USB-C video (as A10) | | |
| D12 | Sensors: auto-rotate, proximity (screen off during calls), light | | |
| D13 | Fingerprint reader | | |
| D14 | GPS (as A14) | | |

## E. Our image

| # | Check | Result | Notes |
|---|---|---|---|
| E1 | `image/build.sh shift-otter`, then `image/flash.sh shift-otter` | | |
| E2 | Boots; `cat /etc/phoneos-release` shows our version | | |
| E3 | `phoneos-hwprobe` output matches D3 | | |
| E4 | Arabic text displays correctly (open a page with Arabic text) | | |
| E5 | A/B slots: `qbootctl` lists slot a and slot b, and which one is active | | |
| E6 | Repeat D4 to D10 on our image | | |

## F. Research only: re-locking with our own key

Re-locking the bootloader with our own signing key is what makes the phone
secure against someone flashing it while it is stolen. **Done wrong, it can
make the phone unusable.** Do not try it on your only phone. For now, only find
out:

| # | Question | Answer | Source |
|---|---|---|---|
| F1 | Does SHIFT support re-locking with a custom key (AVB custom key)? | | |
| F2 | What exact steps does SHIFT or the community document? | | |

## The decision this checklist answers

After A, C and D: **do calls work over VoLTE in Kuwait on mainline Linux (D7)?**

- **Yes:** stay on the mainline path.
- **Only on stock or LineageOS (A3 or C2):** use the Halium fallback for calls
  in phase 2 and 3, keep working on mainline.
- **Not even on stock:** talk to SHIFT and the operator before going further.
