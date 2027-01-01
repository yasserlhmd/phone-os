#!/bin/sh
# Run the same checks as CI, on your own computer, before you push.
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
# The shell links system graphics libraries, so it is only cross-built inside the image build.
cargo check --workspace --exclude phoneos-shell --exclude phoneos-lockscreen --exclude phoneos-notification-panel --exclude phoneos-keyboard-screen --exclude phoneos-settings --exclude phoneos-launcher --locked --target aarch64-unknown-linux-musl
if command -v cargo-deny >/dev/null 2>&1; then cargo deny check; else echo "(cargo-deny not installed: skipped licence check)"; fi
if command -v shellcheck >/dev/null 2>&1; then shellcheck image/*.sh tools/*.sh image/packages/phoneos-shell/phoneos-stop-seat-sessions image/packages/phoneos-shell/phoneos-start-session; else echo "(shellcheck not installed: skipped)"; fi
python3 tools/dashboard_data.py --check
python3 -m unittest discover -s tools
echo "all checks passed"
