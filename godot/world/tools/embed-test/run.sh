#!/usr/bin/env bash
# Copies the world into a host project elsewhere, under another path, and runs
# the host's checks there. Usage: tools/embed-test/run.sh [GODOT_BINARY]
# Exit code 0: all passed. 1: something failed. 3: NOT JUDGED, nothing failed
# but the machine could not be trusted with a frame's length (host/machine.gd).
set -e
here="$(cd "$(dirname "$0")" && pwd)"
world="$(cd "$here/../.." && pwd)"
godot="${1:-}"
if [ -z "$godot" ]; then
	. "$world/../engine.sh"
	godot="$(godot_engine)" || exit 2
fi
build="$(mktemp -d /tmp/coach-embed.XXXXXX)"
python3 -I "$world/tools/relative_paths.py" --check
mkdir -p "$build/vendor/coach-world"
cp "$here"/host/* "$build/"
cp -r "$world/core" "$world/kits" "$world/worlds" "$world/world_view.tscn" "$build/vendor/coach-world/"
"$godot" --headless --path "$build" --import >/dev/null 2>&1
echo "host project: $build"
# Each run has a time limit: a hang fails its test, not the whole.
failed=0
unjudged=""
run() { # seconds, then the host's arguments
	local limit=$1 status=0
	shift
	timeout "$limit" "$godot" --path "$build" --rendering-method mobile --gpu-index 0 --disable-vsync -- "$@" >"$build/run.log" 2>&1 || status=$?
	grep -E -A3 "^ok|^FAIL|^--|^RESULT|^shot|^quitting|SCRIPT ERROR|SHADER ERROR|res://core|res://kits|res://worlds" "$build/run.log" || true
	if [ "$status" = 3 ]; then
		unjudged="$(grep -m1 "^NOT JUDGED" "$build/run.log" || echo "NOT JUDGED")"
	elif [ "$status" != 0 ]; then
		echo "FAIL exit status $status ($*)$([ "$status" = 124 ] && echo ", over ${limit} s")"
		failed=1
	fi
}
run 600
run 600 --free-test
# Before the thread, in the land, in the terrain's tasks and in the scatter.
for at in 0.05 0.5 2.5 6 9 12; do
	run 90 "--quit-at=$at"
done
if [ "$failed" != 0 ]; then
	echo "SOMETHING FAILED"
	exit 1
elif [ -n "$unjudged" ]; then
	echo "$unjudged"
	exit 3
fi
echo "ALL OK"
