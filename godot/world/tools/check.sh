#!/usr/bin/env bash
# The worlds' checks that need no window and give the same answer every time (all
# quick but check_worlds, some minutes): the `worlds` step of
# the gate (`./check`). GODOT names the engine, else godot/engine.sh finds one. Every check is run, also after one has failed.
# Not here, for they need a window or a renderer: check_fades.gd, contract_test.py,
# embed-test/, count_riders.gd, rider_shots.gd. Not here, for they take minutes:
# check_camera.gd, check_ground.gd and check_gantries.gd with --planted, which
# scatters every world (run them after a change to a route or a world).
here="$(cd "$(dirname "$0")/.." && pwd)"
. "$here/../engine.sh"
GODOT="$(godot_engine)" || exit 2
export GODOT
log="$(mktemp)"
trap 'rm -f "$log"' EXIT
failed=0

# run SECONDS COMMAND...: fails on a failed command and on an error the engine prints.
run() {
	local status=0
	"${time_limit[@]}" "$@" >"$log" 2>&1 || status=$?
	if [ "$status" != 0 ] || grep -qE "SCRIPT ERROR|Parse Error|^ERROR:" "$log"; then
		cat "$log"
		echo "worlds: failed (status $status): ${*:2}" >&2
		failed=1
	else
		tail -n 1 "$log"
	fi
}

# A first import makes the cache that the tools' classes are found by.
run 300 "$GODOT" --headless --path "$here/harness" --import
run 300 "$GODOT" --headless --path "$here/harness" -s tools/check_riders.gd
run 120 "$GODOT" --headless --path "$here/harness" -s tools/check_pedals.gd
# The road carried, and no landmark's moving part over it, in every world.
run 1500 "$GODOT" --headless --path "$here/harness" -s tools/check_worlds.gd
run 900 "$GODOT" --headless --path "$here/harness" -s tools/check_gantries.gd
# Every world's lead car on its road, and where the application says.
run 900 "$GODOT" --headless --path "$here/harness" -s tools/check_lead_car.gd
run 300 bash "$here/tools/check_leaks.sh"
run 60 python3 -I "$here/tools/relative_paths.py" --check
exit "$failed"
