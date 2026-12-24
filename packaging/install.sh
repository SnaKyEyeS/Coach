#!/usr/bin/env bash
# Puts Coach among the desktop's applications, for this user only: the entry
# pointing at the `coach` launcher of this checkout, and its icon.
# Run it again after moving the checkout.
set -euo pipefail
here="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
launcher="$(readlink -f "$here/../coach")"
[ -x "$launcher" ] || { echo "install: no launcher at $launcher" >&2; exit 1; }
# In an Exec line a quoted argument escapes these, and a percent sign is doubled.
case "$launcher" in
*[\"\`\$\\]*) echo "install: the path of the checkout has a character a desktop entry cannot hold: $launcher" >&2 && exit 1 ;;
esac
data="${XDG_DATA_HOME:-$HOME/.local/share}"

for png in "$here"/icons/coach-*.png; do
	side="${png##*-}"
	side="${side%.png}"
	install -Dm644 "$png" "$data/icons/hicolor/${side}x${side}/apps/coach.png"
done
install -Dm644 "$here/../godot/ui/design/logo/logo.svg" "$data/icons/hicolor/scalable/apps/coach.svg"

exec_line="\"${launcher//%/%%}\""
mkdir -p "$data/applications"
while IFS= read -r line; do
	printf '%s\n' "${line/@LAUNCHER@/"$exec_line"}"
done <"$here/coach.desktop" >"$data/applications/coach.desktop"
echo "install: Coach is in $data/applications/coach.desktop"
