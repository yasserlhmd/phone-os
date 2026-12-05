#!/bin/sh
# Flash a built image to a real phone over USB.
#
#   image/flash.sh shift-otter      (or fairphone-fp5)
#
# Before you run it:
#   - Read docs/hardware/phase0-checklist.md first. Back up the stock system.
#   - The bootloader must be unlocked (this wipes the phone).
#   - Put the phone in fastboot mode (power + volume down) and plug it in.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=${PHONEOS_WORK:-$HERE/work}
TARGET=${1:?usage: flash.sh <target>}
. "$HERE/targets/$TARGET.env"
[ "$FLASH" = fastboot ] || { echo "$TARGET is not flashed with fastboot" >&2; exit 2; }
grep -q "device = $DEVICE" "$WORK/pmbootstrap_v3.cfg" || {
	echo "last build was not for $DEVICE; run image/build.sh $TARGET first" >&2; exit 2; }
pmb() { python3 "$WORK/pmbootstrap/pmbootstrap.py" -c "$WORK/pmbootstrap_v3.cfg" "$@"; }
printf 'This replaces the system on the connected phone. Type yes to go on: '
read -r answer
[ "$answer" = yes ] || exit 1
pmb flasher flash_rootfs
pmb flasher flash_kernel
echo "done. reboot with: fastboot reboot"
