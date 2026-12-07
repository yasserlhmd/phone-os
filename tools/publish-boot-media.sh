#!/bin/sh
# Push boot-test screenshots and recordings to the boot-test-media branch so
# people can look at them on GitHub. Keeps the latest run in latest/ and each
# run in runs/<run id>/. Used by the Image workflow; needs push rights.
set -eu
SRC=${1:?usage: publish-boot-media.sh DIR}
RUN=${RUN:-local}
SRC_BRANCH=${SRC_BRANCH:-unknown}
BRANCH=boot-test-media
files=$(find "$SRC" -maxdepth 1 \( -name '*.png' -o -name '*.gif' -o -name '*.mp4' -o -name our-shell-log.txt -o -name user-journal.txt \) | sort)
if [ -z "$files" ]; then
	echo "no screenshots to publish"
	exit 0
fi
work=$(mktemp -d)
remote=$(git config --get remote.origin.url)
if git ls-remote --exit-code --heads origin "$BRANCH" >/dev/null 2>&1; then
	git clone --quiet --depth 1 --branch "$BRANCH" "$remote" "$work"
else
	git init --quiet "$work"
	git -C "$work" checkout --quiet -b "$BRANCH"
	git -C "$work" remote add origin "$remote"
fi
# Reuse the checkout's credentials (actions/checkout stores them in the git config).
auth=$(git config --get http.https://github.com/.extraheader || true)
[ -n "$auth" ] && git -C "$work" config http.https://github.com/.extraheader "$auth"
rm -rf "$work/latest"
mkdir -p "$work/latest" "$work/runs/$RUN"
for f in $files; do
	cp "$f" "$work/latest/"
	cp "$f" "$work/runs/$RUN/"
done
{
	echo "# Boot-test screenshots"
	echo
	echo "Latest run: $RUN (branch $SRC_BRANCH), $(date -u '+%Y-%m-%d %H:%M UTC')."
	echo
	for f in $files; do
		n=$(basename "$f")
		case $n in
		*.mp4 | *.txt) echo "- [$n](latest/$n)" ;;
		*) printf -- '- %s\n\n  ![%s](latest/%s)\n' "$n" "$n" "$n" ;;
		esac
	done
} > "$work/README.md"
git -C "$work" add -A
git -C "$work" -c user.name="phone-os CI" -c user.email="phone-os@users.noreply.github.com" \
	commit --quiet -m "Boot-test media from run $RUN"
git -C "$work" push --quiet origin "$BRANCH"
echo "published to branch $BRANCH (latest/ and runs/$RUN/)"
