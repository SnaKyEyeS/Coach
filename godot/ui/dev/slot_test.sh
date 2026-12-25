#!/usr/bin/env bash
# Rides ended, and the app closed, while a world is being built; each run with a
# time limit. It opens a small window for some minutes (not headless: the
# renderer takes part in a build). Nothing is read or written of your own.
set -uo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
. "$here/engine.sh"
godot="$(godot_engine)" || exit 2
data="$(mktemp -d -t coach-slot.XXXXXXXX)"
trap 'rm -rf "$data"' EXIT
failed=0

run() { # limit, label, arguments after --
	local limit="$1" label="$2" code
	shift 2
	XDG_DATA_HOME="$data" "${time_limit[@]}" "$limit" "$godot" --path "$here" --rendering-method mobile \
		--gpu-index 0 --disable-vsync --resolution 320x200 -s res://ui/dev/slot_test.gd -- "$@" 2>&1 |
		grep -E '^slot-test:|SCRIPT ERROR|Parse Error|^ERROR: [^0-9]' | tee "$data/log"
	code=${PIPESTATUS[0]}
	ended=$(date +%s.%N)
	if [ "$code" != 0 ] || grep -qE 'HUNG|SCRIPT ERROR|Parse Error|^ERROR' "$data/log"; then
		echo "slot-test: $label FAILED (exit $code)"
		failed=1
	fi
}

run 900 ends ends
grep -q PASSED "$data/log" || failed=1
for after in 1 3 7; do
	rm -rf "${data:?}/godot"
	run 90 "close at $after s" close "$after" --core=fixture --ride --world
	at=$(sed -n 's/^slot-test: close-at //p' "$data/log")
	[ -n "$at" ] && awk -v a="$at" -v b="$ended" 'BEGIN { printf "slot-test: process gone %.1f s after the close\n", b - a }'
done
run 120 ready ready
[ "$failed" = 0 ] && echo "slot-test: all PASSED" || echo "slot-test: FAILED"
exit "$failed"
