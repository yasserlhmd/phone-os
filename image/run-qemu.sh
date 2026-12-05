#!/bin/sh
# Start the virtual phone built by: image/build.sh qemu-aarch64
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=${PHONEOS_WORK:-$HERE/work}
exec python3 "$WORK/pmbootstrap/pmbootstrap.py" -c "$WORK/pmbootstrap_v3.cfg" qemu --image-size=6G "$@"
