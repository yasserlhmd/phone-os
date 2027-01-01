#!/bin/sh
# Boot the virtual phone with no screen and check that our parts are there.
# Run after: image/build.sh qemu-aarch64
#
# Checks (over SSH, as the test user):
#   - /etc/phoneos-release is installed
#   - our programs phoneos-hwprobe and phoneos-compd are installed and run
#   - an Arabic font is installed
#   - systemd (not OpenRC) runs the system
#   - our screen manager starts at boot (Phosh is gone)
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
check "our screen manager starts at boot" "for i in \$(seq 1 96); do pgrep -f /usr/bin/phoneos-shell >/dev/null && exit 0; sleep 5; done; systemctl status --no-pager phoneos-session 'phoneos-shell@*' 2>&1 | tail -n 20; exit 1"
check "Phosh is not installed" "! command -v phosh && ! test -e /usr/libexec/phosh"
check "GNOME Settings is not installed (ours replaces it)" "! test -e /usr/share/applications/org.gnome.Settings.desktop"
# Evidence for why the shell did or did not start (saved with the artifact).
phone "ls -l /dev/dri 2>&1; echo; systemctl status --no-pager phoneos-session 'phoneos-shell@*' 2>&1 | head -n 40; echo; journalctl -b --no-pager -p warning 2>/dev/null | grep -iE 'phoneos|drm|gpu' | tail -n 60" \
	> "$OUT/shell-diagnostics.txt" 2>&1 || true
# Screenshots and recordings: only the virtual phone's own window, not the
# whole virtual X screen (the window does not sit at the screen's corner).
phone_area() { # prints WxH+X+Y of the virtual phone's window, if found
	command -v xwininfo >/dev/null || return 1
	xwininfo -root -tree | awk '/QEMU/ {
		for (i = 1; i < NF; i++) if ($i ~ /^[0-9]+x[0-9]+[+-]/) {
			split($i, g, /[+-]/); a = $(i + 1); sub(/^[+]/, "", a); split(a, o, /[+]/)
			if (g[1] ~ /^[0-9]+x[0-9]+$/ && o[2] != "") { print g[1] "+" o[1] "+" o[2]; exit }
		}
	}'
}
grab() { # file: save a picture of the virtual phone's screen
	area=$(phone_area || true)
	if [ -n "$area" ]; then
		import -window root -crop "$area" +repage "$1"
	else
		import -window root "$1"
	fi
}
# A screenshot of the virtual phone's screen, when running under a virtual X screen.
if [ -n "${DISPLAY:-}" ] && command -v import >/dev/null; then
	sleep 20
	grab "$OUT/screen.png" && echo "screenshot saved: $OUT/screen.png"
fi
echo "--- shell diagnostics (first lines) ---"
head -n 40 "$OUT/shell-diagnostics.txt"

# Phase 4: our own screen manager is the phone's session. Restart it in
# Arabic and check that it takes the screen and shows an app (the foot
# terminal). The screenshot should show the clock on the right in Arabic digits.
as_root() { # command, run with doas (or sudo) on the phone; answers both password prompts
	PHONE_PW="$PASSWORD" PHONE_PORT="$PORT" PHONE_CMD="$1" expect <<'EXP'
set timeout 180
log_user 1
spawn ssh -tt -p $env(PHONE_PORT) -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR user@localhost "\$(command -v doas || command -v sudo) sh -c '$env(PHONE_CMD)'"
expect {
	-re "assword" { send "$env(PHONE_PW)\r"; exp_continue }
	eof
}
catch wait result
exit [lindex $result 3]
EXP
}
if command -v expect >/dev/null; then
	# A few test apps, so the home screen needs a second page whatever the
	# image installs. Their names start with the last Arabic letter, so they
	# sort last (on page 2) in both languages; they start nothing.
	for i in 1 2 3 4 5 6; do
		printf '[Desktop Entry]\nType=Application\nName=ي تجربة %s\nExec=true boot-test-app-%s\n' "$i" "$i" \
			> "$OUT/zz-boot-test-$i.desktop"
	done
	sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
		-o LogLevel=ERROR "$OUT"/zz-boot-test-*.desktop user@localhost:/tmp/ \
		&& as_root "cp /tmp/zz-boot-test-*.desktop /usr/share/applications/" >/dev/null 2>&1 || true
	if as_root "systemctl set-environment PHONEOS_LANG=ar; systemctl restart phoneos-shell@user.service" > "$OUT/our-shell-start.txt" 2>&1; then
		echo "PASS  asked systemd to restart our screen manager in Arabic"
	else
		echo "FAIL  could not restart our screen manager"
		sed 's/^/      /' "$OUT/our-shell-start.txt"
		fail=1
	fi
	sleep 5
	check "our screen manager is running with an app on screen" "for i in \$(seq 1 36); do pgrep -f /usr/bin/phoneos-shell >/dev/null && pgrep -x foot >/dev/null && exit 0; sleep 5; done; exit 1"
	as_root "journalctl -b --no-pager -o cat -u phoneos-shell@user.service; systemctl status --no-pager -l phoneos-shell@user.service; echo; loginctl list-sessions --no-legend; for s in \$(loginctl list-sessions --no-legend | cut -c1-8); do echo == session \$s; loginctl show-session \$s -p Seat -p VTNr -p TTY -p Active -p State -p Type -p Class -p Service; done; echo; p=\$(systemctl show -p MainPID --value phoneos-shell@user.service); echo main pid \$p; cat /proc/\$p/comm; grep -E \"^(State|PPid)\" /proc/\$p/status; cat /proc/\$p/wchan; echo; cat /proc/\$p/stack; ls -l /proc/\$p/fd; echo; ps -o pid,ppid,stat,comm,args | grep -vE \"\\[|grep\"; echo; systemctl is-active seatd; ls -l /run/seatd.sock /run/user/10000 2>&1; fgconsole 2>&1" \
		> "$OUT/our-shell-journal.txt" 2>&1 || true
	echo "--- our screen manager log (last lines) ---"
	tail -n 80 "$OUT/our-shell-journal.txt"
	if [ -n "${DISPLAY:-}" ] && command -v import >/dev/null; then
		sleep 20
		grab "$OUT/screen-ours.png" && echo "screenshot saved: $OUT/screen-ours.png"
	fi

	# Pretend to be a finger: swipe up to go home, then tap the first app.
	shot() { # name
		if [ -n "${DISPLAY:-}" ] && command -v import >/dev/null; then
			sleep 10
			grab "$OUT/$1.png" && echo "screenshot saved: $OUT/$1.png"
		fi
	}
	home_at() { # "x y" on screen of the last app matching $1 on the home screen
		# Our launcher (launcher role) logs where each app sits in its window,
		# which starts under the 32 px status bar; the shell's own grid, used
		# while there is no launcher, logs screen places.
		line=$(shell_log | grep "launcher app" | grep -- "$1" | tail -n 1)
		add=32
		if [ -z "$line" ]; then
			line=$(shell_log | grep "home app" | grep -- "$1" | tail -n 1)
			add=0
		fi
		x=$(printf '%s' "$line" | sed -n 's/.* x=\([0-9]*\).*/\1/p')
		y=$(printf '%s' "$line" | sed -n 's/.* y=\([0-9]*\).*/\1/p')
		[ -n "$x" ] && [ -n "$y" ] && echo "$x $((y + add))"
	}
	shell_log() { # our shell's own log lines (stdout lands in the journal under its name)
		as_root "journalctl -b --no-pager -o cat SYSLOG_IDENTIFIER=phoneos-shell" 2>/dev/null | tr -d '\r'
	}
	size=$(phone "cat /sys/class/drm/card*-*/modes 2>/dev/null | head -n 1" | tr -d '\r')
	w=${size%x*}
	h=${size#*x}
	echo "screen size: ${w}x${h}"
	sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
		-o LogLevel=ERROR "$HERE/fake-touch.py" user@localhost:/tmp/fake-touch.py
	# Record the screen while the fake finger works (a short video for people to watch).
	rec_pid=
	if [ -n "${DISPLAY:-}" ] && command -v ffmpeg >/dev/null; then
		area=$(phone_area || true)
		[ -n "$area" ] || area=1280x1024+0+0
		rsize=${area%%+*}
		pos=${area#*+}
		echo "recording the phone window: $area"
		ffmpeg -nostdin -loglevel error -y -f x11grab -framerate 10 -video_size "$rsize" -i "$DISPLAY+${pos%%+*},${pos#*+}" \
			-t 300 -pix_fmt yuv420p "$OUT/gestures.mp4" &
		rec_pid=$!
		sleep 4 # let the recording start before the finger moves
	fi
	# The phone starts locked: our screen manager shows the lock screen (QML)
	# on top. A swipe up shows the PIN pad; only the right PIN (the user's
	# password) unlocks. Killing the lock screen must not unlock.
	unlocks() { shell_log | grep -c "state: unlocked" || true; }
	showings() { shell_log | grep -c "lock screen showing" || true; }
	wait_for() { # seconds, then a command that must succeed
		t=$1
		shift
		for _ in $(seq 1 "$t"); do
			"$@" && return 0
			sleep 1
		done
		return 1
	}
	wrongs() { shell_log | grep -c "wrong PIN" || true; }
	# shellcheck disable=SC2329 # called through wait_for
	more_than() { [ "$($1)" -gt "$2" ]; }
	unlock_phone() { # name for screenshots, lock screen showings before, "full" for the hard checks
		before=$(unlocks)
		if wait_for 180 more_than showings "${2:-0}"; then
			echo "PASS  the phone starts locked (lock screen on top)"
		else
			echo "FAIL  the phone starts locked (lock screen on top)"
			shell_log | grep -iE "lock" | tail -n 5 | sed 's/^/      /'
			fail=1
			return
		fi
		shot "$1"
		if [ "${3:-}" = full ]; then
			# RFC-0002: the shell asked the component manager which lock screen
			# fills the lock-screen role, and got ours (the image's default).
			if shell_log | grep "lock screen component" | grep -q "org.phoneos.lockscreen"; then
				echo "PASS  the lock screen comes from the lock-screen role (org.phoneos.lockscreen)"
			else
				echo "FAIL  the lock screen comes from the lock-screen role (org.phoneos.lockscreen)"
				shell_log | grep -iE "component|lock" | tail -n 5 | sed 's/^/      /'
				fail=1
			fi
			# The lock screen dies (as in a crash): still locked, and it comes back.
			shown=$(showings)
			lock_pid=$(shell_log | grep "lock screen started" | tail -n 1 | sed -n 's/.*pid=\([0-9]*\).*/\1/p')
			echo "killing the lock screen (pid ${lock_pid:-unknown})"
			[ -n "$lock_pid" ] && as_root "kill -KILL $lock_pid" >/dev/null 2>&1 || true
			if wait_for 90 more_than showings "$shown" && [ "$(unlocks)" -eq "$before" ]; then
				echo "PASS  killing the lock screen keeps the phone locked (it comes back)"
			else
				echo "FAIL  killing the lock screen keeps the phone locked (it comes back)"
				shell_log | grep -iE "lock" | tail -n 6 | sed 's/^/      /'
				fail=1
			fi
		fi
		as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h * 3 / 4)) $((w / 2)) $((h / 8))" >/dev/null 2>&1 || true
		sleep 3
		shot "$1-pin"
		if [ "${3:-}" = full ]; then
			wrong=$(wrongs)
			as_root "python3 /tmp/fake-touch.py $w $h type 0000" > "$OUT/type-wrong.txt" 2>&1 || true
			if wait_for 30 more_than wrongs "$wrong" && sleep 5 && [ "$(unlocks)" -eq "$before" ]; then
				echo "PASS  a wrong PIN keeps the phone locked"
			else
				echo "FAIL  a wrong PIN keeps the phone locked"
				sed 's/^/      /' "$OUT/type-wrong.txt"
				shell_log | grep -iE "lock|PIN" | tail -n 6 | sed 's/^/      /'
				fail=1
			fi
			shot "$1-wrong"
		fi
		as_root "python3 /tmp/fake-touch.py $w $h type $PASSWORD" > "$OUT/type-right.txt" 2>&1 || true
		if wait_for 60 more_than unlocks "$before"; then
			echo "PASS  the right PIN unlocks"
		else
			echo "FAIL  the right PIN unlocks"
			sed 's/^/      /' "$OUT/type-right.txt"
			shell_log | grep -iE "lock|PIN" | tail -n 6 | sed 's/^/      /'
			fail=1
		fi
	}
	as_root "modprobe uinput 2>/dev/null" >/dev/null 2>&1 || true
	unlock_phone screen-lock 0 full
	as_root "modprobe uinput 2>/dev/null; python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" \
		> "$OUT/touch-swipe.txt" 2>&1 || true
	sleep 3
	if shell_log | grep -q "gesture.*Home"; then
		echo "PASS  swipe up from the bottom goes home"
	else
		echo "FAIL  swipe up from the bottom goes home"
		sed 's/^/      /' "$OUT/touch-swipe.txt"
		fail=1
	fi
	# Home is our launcher app (launcher role, RFC-0007): the shell started
	# it, shows its window, and it lists the apps.
	for _ in $(seq 1 12); do
		shell_log | grep -q "launcher app " && break
		sleep 5
	done
	shot screen-home
	if shell_log | grep -q "launcher ready" && shell_log | grep -qE "launcher apps count=[1-9]" \
		&& shell_log | grep -q "launcher app "; then
		echo "PASS  home screen is our launcher app, listing the apps ($(shell_log | grep "launcher apps" | tail -n 1 | sed 's/.*count=//'))"
	else
		echo "FAIL  home screen is our launcher app, listing the apps"
		shell_log | grep -E "launcher|home screen" | grep -v "launcher app " | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	# Tap Calculator: the shell logs where each app sits on the home screen.
	windows_before=$(shell_log | grep -c "app window opened" || true)
	calc=$(home_at 'program="gnome-calculator"' || true)
	tap_x=${calc% *}
	tap_y=${calc#* }
	echo "Calculator is at ${tap_x:-?},${tap_y:-?}"
	: "${tap_x:=$((w - 2 * w / 4 - w / 8))}" "${tap_y:=$((32 + 2 * 110 + 10 + 32))}"
	as_root "python3 /tmp/fake-touch.py $w $h tap $tap_x $tap_y" > "$OUT/touch-tap.txt" 2>&1 || true
	sleep 3
	if shell_log | grep -q "launching app"; then
		echo "PASS  tapping an app on the home screen starts it ($(shell_log | grep "launching app" | tail -n 1 | sed 's/.*name=//'))"
	else
		echo "FAIL  tapping an app on the home screen starts it"
		sed 's/^/      /' "$OUT/touch-tap.txt"
		fail=1
	fi
	check_window() {
		for _ in $(seq 1 18); do
			[ "$(shell_log | grep -c "app window opened" || true)" -gt "$windows_before" ] && return 0
			sleep 5
		done
		return 1
	}
	if check_window; then
		echo "PASS  the tapped app opened a window on our screen"
	else
		echo "FAIL  the tapped app opened a window on our screen"
		shell_log | grep -iE "launching|could not|window|dbus" | tail -n 10 | sed 's/^/      /'
		fail=1
	fi
	sleep 20 # let the app draw its first frame
	shot screen-app
	# Notifications (RFC-0003): an app sends one the standard way (critical,
	# so its pop-up stays up 10 s), it pops up over the app, and tapping the
	# pop-up pulls the panel down. Each command over SSH takes seconds here
	# and Qt needs a few seconds to draw in the VM, so a script on the phone
	# waits for the pop-up, gives it time to draw, then taps.
	# shellcheck disable=SC2016 # these lines run on the phone, not here
	printf '%s\n' \
		'for i in $(seq 1 120); do' \
		'  journalctl -b -o cat SYSLOG_IDENTIFIER=phoneos-shell | grep -q "notification pop-up opened" && break' \
		'  sleep 0.5' \
		'done' \
		'sleep 6' \
		"python3 /tmp/fake-touch.py $w $h tap $((w / 2)) 60" > "$OUT/tap-popup.sh"
	sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
		-o LogLevel=ERROR "$OUT/tap-popup.sh" user@localhost:/tmp/tap-popup.sh || true
	as_root "sh /tmp/tap-popup.sh" > "$OUT/touch-popup.txt" 2>&1 &
	tap_pid=$!
	if phone "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/\$(id -u)/bus gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications --method org.freedesktop.Notifications.Notify 'الرسائل' 0 '' 'سارة' 'وصلت؟ أنا عند الباب' '[]' \"{'urgency': <byte 2>}\" 0" \
		> "$OUT/notify.txt" 2>&1; then
		echo "PASS  an app can send a notification ($(tr -d '\r\n' < "$OUT/notify.txt"))"
	else
		echo "FAIL  an app can send a notification"
		sed 's/^/      /' "$OUT/notify.txt"
		shell_log | grep -iE "notification" | tail -n 6 | sed 's/^/      /'
		fail=1
	fi
	sleep 4
	shot screen-popup
	wait "$tap_pid" || true
	sleep 4
	if shell_log | grep -q "notification pop-up opened"; then
		echo "PASS  a new notification pops up over the app"
	else
		echo "FAIL  a new notification pops up over the app"
		shell_log | grep -iE "notification" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	if shell_log | grep -q "notification pop-up tapped" && shell_log | grep -q "notifications panel shown"; then
		echo "PASS  tapping the pop-up shows the notifications panel"
	else
		echo "FAIL  tapping the pop-up shows the notifications panel"
		sed 's/^/      /' "$OUT/touch-popup.txt"
		shell_log | grep -iE "notification|gesture" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	shot screen-panel
	# Push the panel away (swipe up from the bottom), then pull it down again
	# from the status bar.
	as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" >/dev/null 2>&1 || true
	sleep 3
	as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) 5 $((w / 2)) $((h / 2))" > "$OUT/touch-panel.txt" 2>&1 || true
	sleep 4
	if [ "$(shell_log | grep -c "notifications panel shown" || true)" -ge 2 ]; then
		echo "PASS  swipe down from the top shows the notifications panel"
	else
		echo "FAIL  swipe down from the top shows the notifications panel"
		sed 's/^/      /' "$OUT/touch-panel.txt"
		shell_log | grep -iE "notification|gesture" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	# Quick settings at the top of the panel: tap the Wi-Fi tile and
	# NetworkManager's Wi-Fi switch follows; tap again to switch it back.
	# The panel logs where each tile is when it comes on screen; the panel
	# window starts under the status bar (32 px).
	radio() { phone "nmcli radio wifi" | tr -d '\r'; }
	tile=$(shell_log | grep "quick tile" | grep "tile=wifiTile" | tail -n 1)
	tx=$(printf '%s' "$tile" | sed -n 's/.* x=\([0-9]*\).*/\1/p')
	ty=$(printf '%s' "$tile" | sed -n 's/.* y=\([0-9]*\).*/\1/p')
	wifi_before=$(radio)
	if [ -n "$tx" ] && [ -n "$ty" ]; then
		as_root "python3 /tmp/fake-touch.py $w $h tap $tx $((ty + 32))" > "$OUT/touch-wifi.txt" 2>&1 || true
		sleep 5
		wifi_after=$(radio)
		shot screen-quick-settings
		as_root "python3 /tmp/fake-touch.py $w $h tap $tx $((ty + 32))" >> "$OUT/touch-wifi.txt" 2>&1 || true
		sleep 5
		wifi_back=$(radio)
	else
		wifi_after=""
		wifi_back=""
	fi
	if [ "$wifi_before" = "enabled" ] && [ "$wifi_after" = "disabled" ] && [ "$wifi_back" = "enabled" ]; then
		echo "PASS  the Wi-Fi tile in quick settings switches Wi-Fi off and on"
	else
		echo "FAIL  the Wi-Fi tile in quick settings switches Wi-Fi off and on (before=$wifi_before after=$wifi_after back=$wifi_back tile=$tx,$ty)"
		sed 's/^/      /' "$OUT/touch-wifi.txt" 2>/dev/null || true
		shell_log | grep -iE "quick tile|radio|airplane" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	# The on-screen keyboard (RFC-0004). The terminal (foot) has a text field
	# that is active whenever it has focus, so the keyboard should have come
	# up by itself after the unlock (text-input-v3).
	if shell_log | grep -q "keyboard shown for a text field"; then
		echo "PASS  the keyboard opens by itself for a text field (terminal)"
	else
		echo "FAIL  the keyboard opens by itself for a text field (terminal)"
		shell_log | grep -iE "keyboard|text field" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	# Go home (that puts the keyboard away), then a tap on the end of the
	# gesture bar (left in Arabic) shows it by hand, and keys type into the app.
	as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" >/dev/null 2>&1 || true
	sleep 3
	shown_before=$(shell_log | grep -c "keyboard shown$" || true)
	as_root "python3 /tmp/fake-touch.py $w $h tap 20 $((h - 5))" > "$OUT/touch-keyboard.txt" 2>&1 || true
	sleep 8
	if [ "$(shell_log | grep -c "keyboard shown$" || true)" -gt "$shown_before" ]; then
		echo "PASS  a tap on the end of the gesture bar shows the keyboard"
	else
		echo "FAIL  a tap on the end of the gesture bar shows the keyboard"
		sed 's/^/      /' "$OUT/touch-keyboard.txt"
		shell_log | grep -iE "keyboard|gesture" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	shot screen-keyboard
	# Key positions for the 1280x800 virtual phone (see crates/keyboard and
	# the keyboard's QML): the globe key, then 123 in English, then 7.
	if [ "$w" = 1280 ] && [ "$h" = 800 ]; then
		for key in "958 737" "177 737" "813 503"; do
			as_root "python3 /tmp/fake-touch.py $w $h tap $key" >/dev/null 2>&1 || true
			sleep 3
		done
		if shell_log | grep -q "typed from the keyboard"; then
			echo "PASS  keys on the on-screen keyboard type into the app"
		else
			echo "FAIL  keys on the on-screen keyboard type into the app"
			shell_log | grep -iE "keyboard|keymap" | tail -n 8 | sed 's/^/      /'
			fail=1
		fi
		sleep 3
		shot screen-keyboard-typed
		# The key that puts the keyboard away (bottom right in English).
		hidden_before=$(shell_log | grep -c "keyboard hidden$" || true)
		as_root "python3 /tmp/fake-touch.py $w $h tap 1131 737" >/dev/null 2>&1 || true
		sleep 3
		if [ "$(shell_log | grep -c "keyboard hidden$" || true)" -gt "$hidden_before" ]; then
			echo "PASS  the keyboard's hide key puts it away"
		else
			echo "FAIL  the keyboard's hide key puts it away"
			shell_log | grep -iE "keyboard" | tail -n 8 | sed 's/^/      /'
			fail=1
		fi
	else
		echo "SKIP  typing on the keyboard (key positions are for a 1280x800 screen, this one is ${w}x${h})"
	fi
	# Swipe up again to go home from the app, then stop the recording.
	as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" >/dev/null 2>&1 || true
	sleep 5
	if [ -n "$rec_pid" ]; then
		kill -TERM "$rec_pid" 2>/dev/null || true
		wait "$rec_pid" 2>/dev/null || true
		# A small animated picture that opens anywhere.
		ffmpeg -nostdin -loglevel error -y -i "$OUT/gestures.mp4" -vf "fps=6,scale=640:-1:flags=lanczos" "$OUT/gestures.gif" \
			&& echo "recording saved: $OUT/gestures.mp4 and gestures.gif"
	fi
	# Our Settings app: open it from the home screen, pick English on the
	# Language page and check the choice is saved for the shell; then put
	# the Arabic choice back and remove the file so later steps keep using
	# the session's language. Apps start under the status bar (32 px).
	at_xy() { # "x y" from the last log line matching $1 and $2
		line=$(shell_log | grep "$1" | grep -- "$2" | tail -n 1)
		x=$(printf '%s' "$line" | sed -n 's/.* x=\([0-9]*\).*/\1/p')
		y=$(printf '%s' "$line" | sed -n 's/.* y=\([0-9]*\).*/\1/p')
		[ -n "$x" ] && [ -n "$y" ] && echo "$x $y"
	}
	windows_before=$(shell_log | grep -c "app window opened" || true)
	settings_at=$(home_at 'program="phoneos-settings"' || true)
	if [ -n "$settings_at" ]; then
		as_root "python3 /tmp/fake-touch.py $w $h tap $settings_at" > "$OUT/touch-settings.txt" 2>&1 || true
	fi
	opened=no
	for _ in $(seq 1 18); do
		if [ "$(shell_log | grep -c "app window opened" || true)" -gt "$windows_before" ] \
			&& at_xy "settings control" "control=row-language" >/dev/null; then
			opened=yes
			break
		fi
		sleep 5
	done
	if [ "$opened" = yes ]; then
		echo "PASS  the Settings app opens from the home screen"
	else
		echo "FAIL  the Settings app opens from the home screen (icon at ${settings_at:-?})"
		shell_log | grep -iE "home app.*settings|launching|settings" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	picked=""
	if [ "$opened" = yes ]; then
		sleep 3 # let it settle at full size; it logs where its rows are again
		xy=$(at_xy "settings control" "control=row-language")
		as_root "python3 /tmp/fake-touch.py $w $h tap ${xy% *} $((${xy#* } + 32))" >/dev/null 2>&1 || true
		sleep 5
		if xy=$(at_xy "settings control" "control=lang-en"); then
			as_root "python3 /tmp/fake-touch.py $w $h tap ${xy% *} $((${xy#* } + 32))" >/dev/null 2>&1 || true
			sleep 4
			picked=$(phone "cat ~/.config/phoneos/language 2>/dev/null" | tr -d '\r\n')
			shot screen-settings-language
			if xy=$(at_xy "settings control" "control=lang-ar"); then
				as_root "python3 /tmp/fake-touch.py $w $h tap ${xy% *} $((${xy#* } + 32))" >/dev/null 2>&1 || true
				sleep 3
			fi
		fi
	fi
	if [ "$picked" = en ] && shell_log | grep -qE 'language picked language="?en'; then
		echo "PASS  picking English in Settings saves it for the next start"
	else
		echo "FAIL  picking English in Settings saves it for the next start (file says \"$picked\")"
		shell_log | grep -iE "settings control|language" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	phone "rm -f ~/.config/phoneos/language" >/dev/null 2>&1 || true
	as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" >/dev/null 2>&1 || true
	sleep 3
	# Changing the PIN (RFC-0005): the phoneos-pin service on the system bus
	# refuses a wrong current PIN and a weak new one, takes a good one, and
	# the new PIN then works (it is used to change it back). The PIN is the
	# login password, so it must end as it started.
	pin_call() { # current new -> the service's answer
		phone "gdbus call --system --dest org.phoneos.Pin1 --object-path /org/phoneos/Pin1 --method org.phoneos.Pin1.ChangePin '$1' '$2' 2>&1" | tr -d '\r'
	}
	pin_wrong=$(pin_call 999999 135792)
	pin_weak=$(pin_call "$PASSWORD" 1234)
	# The good change and the change back run in one login: SSH logs in
	# with the PIN, so a new login between them would use the old one.
	pin_pair=$(phone "for p in '$PASSWORD 135792' '135792 $PASSWORD'; do set -- \$p; gdbus call --system --dest org.phoneos.Pin1 --object-path /org/phoneos/Pin1 --method org.phoneos.Pin1.ChangePin \"\$1\" \"\$2\" 2>&1; done" | tr -d '\r')
	pin_good=$(printf '%s\n' "$pin_pair" | sed -n 1p)
	pin_back=$(printf '%s\n' "$pin_pair" | sed -n 2p)
	if printf '%s' "$pin_wrong" | grep -q "Error.WrongPin" \
		&& printf '%s' "$pin_weak" | grep -q "Error.TooWeak" \
		&& [ "$pin_good" = "()" ] && [ "$pin_back" = "()" ]; then
		echo "PASS  the PIN can be changed (wrong and weak PINs refused, the new one works)"
	else
		echo "FAIL  the PIN can be changed (wrong: $pin_wrong; weak: $pin_weak; good: $pin_good; back: $pin_back)"
		as_root "journalctl -b --no-pager -o cat -u phoneos-pin.service" 2>/dev/null | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	# The same home screen in English, for comparison.
	# Picking parts (RFC-0006): the same helper saves which lock screen is
	# used. Changing the lock screen needs the PIN; a wrong one saves
	# nothing. The file must stay root's and readable, and picking the
	# default again removes the line.
	part_call() { # role component pin -> the helper's answer
		phone "gdbus call --system --dest org.phoneos.Pin1 --object-path /org/phoneos/Parts1 --method org.phoneos.Parts1.Choose '$1' '$2' '$3' 2>&1" | tr -d '\r'
	}
	part_wrong=$(part_call lock-screen org.swaywm.swaylock 999999)
	part_wrong_file=$(phone "cat /etc/phoneos/roles.toml 2>/dev/null" | tr -d '\r')
	part_good=$(part_call lock-screen org.swaywm.swaylock "$PASSWORD")
	part_file=$(phone "stat -c '%U %a' /etc/phoneos/roles.toml; cat /etc/phoneos/roles.toml" 2>&1 | tr -d '\r')
	part_missing=$(part_call lock-screen org.example.missing "$PASSWORD")
	part_back=$(part_call lock-screen org.phoneos.lockscreen "$PASSWORD")
	part_back_file=$(phone "cat /etc/phoneos/roles.toml" 2>&1 | tr -d '\r')
	if printf '%s' "$part_wrong" | grep -q "Error.WrongPin" \
		&& ! printf '%s' "$part_wrong_file" | grep -q swaylock \
		&& [ "$part_good" = "()" ] \
		&& printf '%s' "$part_file" | grep -q "^root 644" \
		&& printf '%s' "$part_file" | grep -q 'lock-screen = "org.swaywm.swaylock"' \
		&& printf '%s' "$part_missing" | grep -q "Error.NotFound" \
		&& [ "$part_back" = "()" ] && ! printf '%s' "$part_back_file" | grep -q "lock-screen"; then
		echo "PASS  Settings' helper picks the lock screen (needs the PIN, only installed ones)"
	else
		echo "FAIL  Settings' helper picks the lock screen (wrong: $part_wrong; good: $part_good; missing: $part_missing; back: $part_back)"
		printf '%s\n' "$part_file" | sed 's/^/      /'
		as_root "journalctl -b --no-pager -o cat -u phoneos-pin.service" 2>/dev/null | tail -n 8 | sed 's/^/      /'
		fail=1
	fi

	# Home pages: apps that don't fit on the first page go on the next one.
	# In Arabic the next page comes in from the left, so a swipe to the
	# right turns to it; a tap there opens that page's app.
	pages=$(shell_log | grep "launcher page page=" | tail -n 1 | sed -n 's/.* pages=\([0-9]*\).*/\1/p')
	if [ "${pages:-1}" -ge 2 ]; then
		page2=$(shell_log | grep "launcher app" | grep " page=2 " | tail -n 1)
		page2_program=$(printf '%s' "$page2" | sed -n 's/.*program="\([^"]*\)".*/\1/p')
		page2_at=$(home_at " page=2 " || true)
		turns=$(shell_log | grep -c "launcher page page=2" || true)
		launches=$(shell_log | grep -c "launching app" || true)
		as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 4)) $((h / 2)) $((w * 3 / 4)) $((h / 2))" >/dev/null 2>&1 || true
		sleep 3
		shot screen-home-page2
		turned=no
		[ "$(shell_log | grep -c "launcher page page=2" || true)" -gt "$turns" ] && turned=yes
		if [ "$turned" = yes ] && [ -n "$page2_at" ]; then
			as_root "python3 /tmp/fake-touch.py $w $h tap $page2_at" >/dev/null 2>&1 || true
			sleep 5
		fi
		if [ "$turned" = yes ] && [ "$(shell_log | grep -c "launching app" || true)" -gt "$launches" ] \
			&& shell_log | grep "launching app" | tail -n 1 | grep -qF "\"$page2_program\""; then
			echo "PASS  a swipe turns to the second home page, and its app opens ($page2_program)"
		else
			echo "FAIL  a swipe turns to the second home page, and its app opens (turned: $turned; app: ${page2_program:-?} at ${page2_at:-?})"
			shell_log | grep -E "launcher page|launching app" | tail -n 6 | sed 's/^/      /'
			fail=1
		fi
		# Home again, and back to the first page for the checks after this.
		as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" >/dev/null 2>&1 || true
		sleep 2
		as_root "python3 /tmp/fake-touch.py $w $h swipe $((w * 3 / 4)) $((h / 2)) $((w / 4)) $((h / 2))" >/dev/null 2>&1 || true
		sleep 2
	else
		echo "SKIP  home pages (all ${pages:-?} apps fit on one page)"
	fi

	shown=$(shell_log | grep -c "lock screen showing" || true)
	as_root "systemctl set-environment PHONEOS_LANG=en; systemctl restart phoneos-shell@user.service" >/dev/null 2>&1 || true
	sleep 10
	unlock_phone screen-lock-en "$shown"
	as_root "python3 /tmp/fake-touch.py $w $h swipe $((w / 2)) $((h - 5)) $((w / 2)) $((h / 2))" >/dev/null 2>&1 || true
	shot screen-home-en

	# Lock-screen interface 1.1: a standard lock screen (swaylock, on the
	# ext-session-lock protocol) picked in the root-owned choices file. It
	# locks, a wrong PIN keeps the phone locked, the right one unlocks.
	printf '[chosen]\nlock-screen = "org.swaywm.swaylock"\n' > "$OUT/chosen-roles.toml"
	sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
		-o LogLevel=ERROR "$OUT/chosen-roles.toml" user@localhost:/tmp/chosen-roles.toml
	as_root "install -D -o root -g root -m 644 /tmp/chosen-roles.toml /etc/phoneos/roles.toml && systemctl restart phoneos-shell@user.service" >/dev/null 2>&1 || true
	# shellcheck disable=SC2317,SC2329 # called through wait_for
	session_locks() { shell_log | grep -c "locked the session (ext-session-lock)" || true; }
	if wait_for 180 more_than session_locks 0; then
		echo "PASS  a standard lock screen (swaylock) locks the phone over ext-session-lock"
	else
		echo "FAIL  a standard lock screen (swaylock) locks the phone over ext-session-lock"
		as_root "cat /etc/phoneos/roles.toml" 2>&1 | sed 's/^/      /'
		shell_log | grep -iE "lock|component" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	sleep 5
	shot screen-swaylock
	sl_unlocks() { shell_log | grep -c "unlocked the session" || true; }
	as_root "python3 /tmp/fake-touch.py $w $h type 13579" >/dev/null 2>&1 || true
	sleep 8
	if [ "$(sl_unlocks)" -eq 0 ]; then
		echo "PASS  a wrong PIN keeps swaylock locked"
	else
		echo "FAIL  a wrong PIN keeps swaylock locked"
		fail=1
	fi
	as_root "python3 /tmp/fake-touch.py $w $h type $PASSWORD" > "$OUT/type-swaylock.txt" 2>&1 || true
	if wait_for 60 more_than sl_unlocks 0; then
		echo "PASS  the right PIN unlocks swaylock (unlock_and_destroy)"
	else
		echo "FAIL  the right PIN unlocks swaylock (unlock_and_destroy)"
		sed 's/^/      /' "$OUT/type-swaylock.txt"
		shell_log | grep -iE "lock" | tail -n 8 | sed 's/^/      /'
		fail=1
	fi
	as_root "rm -f /etc/phoneos/roles.toml" >/dev/null 2>&1 || true

	# The lock screen (our first QML screen): a picture straight from Qt in
	# each language (no display needed). On the screen it was checked above.
	for lang in ar en; do
		for show in clock pin; do
			name=lock-$lang
			[ "$show" = pin ] && name=lock-pin-$lang
			if phone "PHONEOS_LANG=$lang PHONEOS_LOCKSCREEN_SHOW=$show QT_QPA_PLATFORM=offscreen PHONEOS_LOCKSCREEN_SNAPSHOT=/tmp/$name.png timeout 120 phoneos-lockscreen" \
				> "$OUT/$name.txt" 2>&1 \
				&& sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
					-o LogLevel=ERROR "user@localhost:/tmp/$name.png" "$OUT/$name.png"; then
				echo "PASS  lock screen draws in $lang (QML, $show)"
			else
				echo "FAIL  lock screen draws in $lang (QML, $show)"
				tail -n 10 "$OUT/$name.txt" | sed 's/^/      /'
				fail=1
			fi
		done
	done
	# The notifications panel: a picture straight from Qt with sample
	# notifications, in each language.
	for lang in ar en; do
		name=notifications-$lang
		if phone "PHONEOS_LANG=$lang PHONEOS_NOTIFICATIONS_DEMO=1 QT_QPA_PLATFORM=offscreen PHONEOS_NOTIFICATIONS_SNAPSHOT=/tmp/$name.png timeout 120 phoneos-notification-panel" \
			> "$OUT/$name.txt" 2>&1 \
			&& sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
				-o LogLevel=ERROR "user@localhost:/tmp/$name.png" "$OUT/$name.png" \
			&& sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
				-o LogLevel=ERROR "user@localhost:/tmp/$name-popup.png" "$OUT/$name-popup.png"; then
			echo "PASS  notifications panel and pop-up draw in $lang (QML)"
		else
			echo "FAIL  notifications panel and pop-up draw in $lang (QML)"
			tail -n 10 "$OUT/$name.txt" | sed 's/^/      /'
			fail=1
		fi
	done
	# The Settings app: pictures straight from Qt with sample networks.
	for lang in ar en; do
		for page in wifi language pin parts; do
			name=settings-$page-$lang
			if phone "PHONEOS_LANG=$lang PHONEOS_SETTINGS_DEMO=1 PHONEOS_SETTINGS_PAGE=$page QT_QPA_PLATFORM=offscreen PHONEOS_SETTINGS_SNAPSHOT=/tmp/$name.png timeout 120 phoneos-settings" \
				> "$OUT/$name.txt" 2>&1 \
				&& sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
					-o LogLevel=ERROR "user@localhost:/tmp/$name.png" "$OUT/$name.png"; then
				echo "PASS  Settings $page page draws in $lang (QML)"
			else
				echo "FAIL  Settings $page page draws in $lang (QML)"
				tail -n 10 "$OUT/$name.txt" | sed 's/^/      /'
				fail=1
			fi
		done
	done
	# The keyboard: a picture straight from Qt in each language.
	for lang in ar en; do
		name=keyboard-$lang
		if phone "PHONEOS_LANG=$lang QT_QPA_PLATFORM=offscreen PHONEOS_KEYBOARD_SNAPSHOT=/tmp/$name.png timeout 120 phoneos-keyboard-screen" \
			> "$OUT/$name.txt" 2>&1 \
			&& sshpass -p "$PASSWORD" scp -P "$PORT" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
				-o LogLevel=ERROR "user@localhost:/tmp/$name.png" "$OUT/$name.png"; then
			echo "PASS  keyboard draws in $lang (QML)"
		else
			echo "FAIL  keyboard draws in $lang (QML)"
			tail -n 10 "$OUT/$name.txt" | sed 's/^/      /'
			fail=1
		fi
	done
	shell_log > "$OUT/our-shell-log.txt" || true
	# Everything the phone user's programs logged (apps started from the home
	# screen write their errors here), for finding why an app shows nothing.
	as_root "journalctl -b --no-pager -o short-monotonic _UID=\$(id -u user)" 2>/dev/null | tr -d '\r' | tail -n 400 \
		> "$OUT/user-journal.txt" || true
	echo "--- our screen manager's own log (first lines) ---"
	head -n 40 "$OUT/our-shell-log.txt"
else
	echo "SKIP  our screen manager (install 'expect' on this computer to run this check)"
fi

phone "phoneos-hwprobe --json" > "$OUT/hwprobe.json" 2>/dev/null || true
phone "systemctl is-system-running" > "$OUT/system-state.txt" 2>&1 || true
echo "system state: $(cat "$OUT/system-state.txt")  (informational)"
phone "systemctl --failed --no-legend" > "$OUT/failed-units.txt" 2>&1 || true

if [ "$fail" = 0 ]; then echo "boot test passed"; else echo "boot test FAILED"; fi
exit "$fail"
