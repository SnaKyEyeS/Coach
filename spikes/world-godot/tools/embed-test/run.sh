#!/usr/bin/env bash
# Copies the world into a host project elsewhere, under another path, and runs
# the host's checks there. Usage: tools/embed-test/run.sh [GODOT_BINARY]
set -e
here="$(cd "$(dirname "$0")" && pwd)"
world="$(cd "$here/../.." && pwd)"
godot="${1:-${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}}"
build="$(mktemp -d /tmp/coach-embed.XXXXXX)"
python3 -I "$world/tools/relative_paths.py" --check
mkdir -p "$build/vendor/coach-world"
cp "$here"/host/* "$build/"
cp -r "$world/core" "$world/kits" "$world/worlds" "$world/world_view.tscn" "$build/vendor/coach-world/"
"$godot" --headless --path "$build" --import >/dev/null 2>&1
echo "host project: $build"
# Each run has a time limit: a hang fails its test, not the whole.
failed=0
run() { # seconds, then the host's arguments
	local limit=$1 status=0
	shift
	timeout "$limit" "$godot" --path "$build" --rendering-method mobile --gpu-index 0 --disable-vsync -- "$@" >"$build/run.log" 2>&1 || status=$?
	grep -E -A3 "^ok|^FAIL|^RESULT|^shot|^quitting|SCRIPT ERROR|SHADER ERROR|res://core|res://kits|res://worlds" "$build/run.log" || true
	if [ "$status" != 0 ]; then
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
[ "$failed" = 0 ] && echo "ALL OK" || echo "SOMETHING FAILED"
exit "$failed"
