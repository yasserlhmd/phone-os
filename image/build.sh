#!/bin/sh
# Build a phone-os image with Nura's build tool (pmbootstrap).
#
#   image/build.sh [target]        target = qemu-aarch64 (default), shift-otter, fairphone-fp5
#
# What it does, step by step:
#   1. Downloads pmbootstrap and Nura's package recipes (pmaports) at the
#      versions pinned in image/pins.env.
#   2. Copies our own package recipes (image/packages) into that recipe tree.
#   3. Writes a pmbootstrap config for the chosen phone.
#   4. Builds our Rust services from this checkout and installs the image.
#   5. Exports the finished files to image/out/<target>/.
#
# Needs: Linux, git, python3, sudo (pmbootstrap uses chroots). About 10 GB free.
# Status: written before we had a phone or a first run. Expect to fix small
# things on the first real run, and record what you changed in the PR.
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
TARGET=${1:-qemu-aarch64}
WORK=${PHONEOS_WORK:-$HERE/work}
OUT=$HERE/out/$TARGET
PASSWORD=${PHONEOS_PASSWORD:-147147}   # test images only; change on the phone

[ -f "$HERE/targets/$TARGET.env" ] || { echo "unknown target: $TARGET" >&2; ls "$HERE/targets" >&2; exit 2; }
. "$HERE/pins.env"
. "$HERE/targets/$TARGET.env"

mkdir -p "$WORK" "$OUT"

fetch() { # url ref dir
	# A partial clone keeps every branch (pmbootstrap reads origin/main) but
	# only downloads file contents as needed.
	if [ ! -d "$3/.git" ]; then
		git clone --filter=blob:none "$1" "$3"
	else
		git -C "$3" fetch origin
	fi
	git -C "$3" checkout -q "$2"
}

echo ">> 1. fetching pmbootstrap $PMBOOTSTRAP_REF and pmaports $PMAPORTS_REF"
fetch "$PMBOOTSTRAP_URL" "$PMBOOTSTRAP_REF" "$WORK/pmbootstrap"
fetch "$PMAPORTS_URL" "$PMAPORTS_REF" "$WORK/pmaports"
python3 "$HERE/pmb-tolerate-duplicate-keys.py" "$WORK/pmbootstrap"

echo ">> 2. adding our packages"
# UI packages must live in main/ for pmbootstrap to offer them; the rest go in phoneos/.
rm -rf "$WORK/pmaports/phoneos" "$WORK/pmaports/main/postmarketos-ui-phoneos"
mkdir -p "$WORK/pmaports/phoneos"
for pkg in "$HERE"/packages/*; do
	case $(basename "$pkg") in
	postmarketos-ui-*) cp -r "$pkg" "$WORK/pmaports/main/" ;;
	*) cp -r "$pkg" "$WORK/pmaports/phoneos/" ;;
	esac
done

echo ">> 3. configuring for $DEVICE"
CFG=$WORK/pmbootstrap_v3.cfg
cat > "$CFG" <<CFGEOF
[pmbootstrap]
aports = $WORK/pmaports
work = $WORK/pmb-work
device = $DEVICE
ui = phoneos
user = user
hostname = phoneos
locale = en_US.UTF-8
timezone = Asia/Kuwait
service_manager = systemd
is_default_channel = False
CFGEOF
[ -n "${KERNEL:-}" ] && echo "kernel = $KERNEL" >> "$CFG"

pmb() {
	# -t: the Rust shell compiles under an emulated aarch64 CPU and can be silent
	# for more than pmbootstrap's default 15 minutes; allow an hour.
	python3 "$WORK/pmbootstrap/pmbootstrap.py" -c "$CFG" -y -t 3600 "$@" || {
		echo "pmbootstrap $1 failed; last lines of its log:" >&2
		tail -n 80 "$WORK/pmb-work/log.txt" >&2
		exit 1
	}
}

echo ">> 4. initialising pmbootstrap (accepts the answers from the config above)"
# init asks questions; pressing Enter keeps the value already in the config.
yes '' | timeout 1800 python3 "$WORK/pmbootstrap/pmbootstrap.py" -c "$CFG" init

# init can drop settings it does not ask about, so set these again after it.
pmb config service_manager systemd
echo "service manager setting: $(pmb config service_manager)"

# Our packages share one cargo target folder in pmbootstrap's Rust cache
# (/mnt/pmbootstrap/rust in the build chroot), which CI also keeps between
# runs. The build user (uid 12345 in pmbootstrap's chroots) must be able to
# write there, or every package compiles all shared crates again.
RUST_CACHE=$WORK/pmb-work/cache_rust
sudo mkdir -p "$RUST_CACHE"
sudo chown 12345:12345 "$RUST_CACHE"
[ -d "$RUST_CACHE/phoneos-target" ] && sudo chown -R 12345:12345 "$RUST_CACHE/phoneos-target"

echo ">> 5. building our services and screen manager from this checkout and installing"
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-services
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-pin
# The lock screen first: the shell package depends on it, and a --src
# build refuses to start while a dependency still needs building.
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-lockscreen
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-notification-panel
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-keyboard-screen
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-settings
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-launcher
pmb build --arch "$ARCH" --force --src "$REPO" phoneos-shell
echo "shared Rust build cache: $(sudo du -sh "$RUST_CACHE" 2>/dev/null | cut -f1)"
# What cargo had to compile and what it could reuse (to see whether the
# cache works).
echo "cargo: $(grep -c ' Compiling ' "$WORK/pmb-work/log.txt" || true) crates compiled, $(grep -c ' Fresh ' "$WORK/pmb-work/log.txt" || true) reused"
grep -oE ' Compiling [a-z0-9_-]+' "$WORK/pmb-work/log.txt" | sort | uniq -c | sort -rn | head -n 25 || true
echo "why cargo compiled again (first reasons):"
grep -E 'fingerprint.*(dirty|stale|error)' "$WORK/pmb-work/log.txt" | sed -E 's/^.*(dirty|stale|error)/\1/' | cut -c1-200 | sort | uniq -c | sort -rn | head -n 30 || true
grep -E 'build flags from abuild' "$WORK/pmb-work/log.txt" | sort | uniq -c | cut -c1-400 || true
pmb install --password "$PASSWORD"

echo ">> 6. exporting to $OUT"
pmb export "$OUT"
echo "done: $OUT"
case $FLASH in
none) echo "start it with: image/run-qemu.sh" ;;
fastboot) echo "flash it with: image/flash.sh $TARGET  (phone in fastboot mode, bootloader unlocked)" ;;
esac
