#!/bin/sh
# Boot the virtual phone with no screen and check that our parts are there.
# Run after: image/build.sh qemu-aarch64
#
# Checks (over SSH, as the test user):
#   - /etc/phoneos-release is installed
#   - our programs phoneos-hwprobe and phoneos-compd are installed and run
#   - an Arabic font is installed
#   - systemd (not OpenRC) runs the system
#   - the interim shell (Phosh) starts
# Also saves phoneos-hwprobe's JSON report to image/out/boot-test/.
#
# On a computer with no KVM (like GitHub's runners) the phone CPU is fully
# emulated, so booting takes several minutes.
set -eu

HERE=$(cd "$(dirname "$0")" && pwd)
WORK=${PHONEOS_WORK:-$HERE/work}
PASSWORD=${PHONEOS_PASSWORD:-147147}
PORT=${PHONEOS_SSH_PORT:-2222}
WAIT=${PHONEOS_BOOT_TIMEOUT:-1500}   # seconds
OUT=$HERE/out/boot-test
mkdir -p "$OUT"

command -v sshpass >/dev/null || { echo "needs sshpass (apt install sshpass)" >&2; exit 2; }

echo ">> starting the virtual phone (display: ${PHONEOS_QEMU_DISPLAY:-none})"
# With --display none QEMU adds no graphics card, so the shell cannot start.
# In CI we run under a virtual X screen (xvfb-run) and use --display sdl.
# pmbootstrap always gives an arm64 virtual phone a 3D graphics card
# (virtio-gpu-gl), which needs OpenGL on the host; under Xvfb, Mesa's
# software renderer provides it. Without a display we turn GL off.
DISPLAY_MODE=${PHONEOS_QEMU_DISPLAY:-none}
GL_FLAG=""
[ "$DISPLAY_MODE" = none ] && GL_FLAG="--no-gl"
export LIBGL_ALWAYS_SOFTWARE=1
# shellcheck disable=SC2086 # GL_FLAG is empty or one word
python3 "$WORK/pmbootstrap/pmbootstrap.py" -c "$WORK/pmbootstrap_v3.cfg" qemu \
	--display "$DISPLAY_MODE" $GL_FLAG --memory 2048 --image-size 6G --port "$PORT" \
	> "$OUT/qemu.log" 2>&1 &
QEMU_PID=$!

# shellcheck disable=SC2329 # called by the EXIT trap
stop() {
	kill "$QEMU_PID" 2>/dev/null || true
	pkill -f "qemu-system-aarch64" 2>/dev/null || true
}
trap stop EXIT

phone() {
	sshpass -p "$PASSWORD" ssh -p "$PORT" \
		-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
		-o ConnectTimeout=10 -o LogLevel=ERROR user@localhost "$@"
}

echo ">> waiting up to $WAIT seconds for it to boot"
start=$(date +%s)
until phone true 2>/dev/null; do
	if ! kill -0 "$QEMU_PID" 2>/dev/null; then
		echo "the virtual phone stopped; last lines of its log:" >&2
		tail -n 60 "$OUT/qemu.log" >&2
		exit 1
	fi
	if [ $(($(date +%s) - start)) -ge "$WAIT" ]; then
		echo "no SSH after $WAIT seconds; last lines of the log:" >&2
		tail -n 60 "$OUT/qemu.log" >&2
		exit 1
	fi
	sleep 15
done
echo "booted in $(($(date +%s) - start)) seconds"

fail=0
check() { # name, command
	if phone "$2" > "$OUT/check.out" 2>&1; then
		echo "PASS  $1"
	else
		echo "FAIL  $1"
		sed 's/^/      /' "$OUT/check.out"
		fail=1
	fi
}

check "phone-os release file installed" "cat /etc/phoneos-release"
check "phoneos-hwprobe runs" "phoneos-hwprobe"
check "phoneos-compd installed" "command -v phoneos-compd"
check "Arabic font installed" "fc-list | grep -qi 'arabic'"
check "systemd is the service manager" "test -d /run/systemd/system"
# The home screen is slow to start on a fully emulated CPU: allow 8 minutes.
check "interim shell (Phosh) is running" "for i in \$(seq 1 96); do pgrep -f /phosh >/dev/null && exit 0; sleep 5; done; ps -o pid,args | grep -iE 'phoc|phosh|gnome-session' | grep -v grep; exit 1"
# Evidence for why the shell did or did not start (saved with the artifact).
phone "ls -l /dev/dri 2>&1; echo; systemctl status --no-pager tinydm greetd 2>&1 | head -n 40; echo; journalctl -b --no-pager -p warning 2>/dev/null | grep -iE 'phosh|tinydm|greetd|phoc|drm|gpu' | tail -n 60" \
	> "$OUT/shell-diagnostics.txt" 2>&1 || true
# A screenshot of the virtual phone's screen, when running under a virtual X screen.
if [ -n "${DISPLAY:-}" ] && command -v import >/dev/null; then
	sleep 20
	import -window root "$OUT/screen.png" && echo "screenshot saved: $OUT/screen.png"
fi
echo "--- shell diagnostics (first lines) ---"
head -n 40 "$OUT/shell-diagnostics.txt"

phone "phoneos-hwprobe --json" > "$OUT/hwprobe.json" 2>/dev/null || true
phone "systemctl is-system-running" > "$OUT/system-state.txt" 2>&1 || true
echo "system state: $(cat "$OUT/system-state.txt")  (informational)"
phone "systemctl --failed --no-legend" > "$OUT/failed-units.txt" 2>&1 || true

if [ "$fail" = 0 ]; then echo "boot test passed"; else echo "boot test FAILED"; fi
exit "$fail"
