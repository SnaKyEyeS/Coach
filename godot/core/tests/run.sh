#!/usr/bin/env bash
# Tests core_client.gd against a real host on simulated devices, without a window:
#   godot/core/tests/run.sh
# It uses the coach-host of the debug build (COACH_HOST names another) and the Godot of
# engine.sh (GODOT names another). Data, socket and project are temporary: nothing of
# the rider's is touched, and the rest of the interface is not loaded.
# Ends with 0 only if every check passed. `run.sh measure.gd` prints figures instead.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
script="${1:-core_client_test.gd}"
# A host that is started here reaches this computer and nothing else.
export COACH_LOOPBACK_ONLY=1
. "$here/../../engine.sh"
godot="$(godot_engine)" || exit 2
export COACH_HOST="${COACH_HOST:-$here/../../../target/debug/coach-host}"
[ -x "$COACH_HOST" ] || { echo "no $COACH_HOST: cargo build -p coach-host" >&2; exit 2; }

work="$(mktemp -d)"
end_hosts() {
	# Every host that was started here says who it is in its lock.
	for lock in "$work"/*/host.lock; do
		[ -e "$lock" ] || continue
		kill "$(sed 's/.*"pid":\([0-9]*\).*/\1/' "$lock")" 2>/dev/null || true
	done
	sleep 1
	rm -rf "$work"
}
trap end_hosts EXIT
export COACH_DATA_DIR="$work/data" COACH_SIMULATED=1
export XDG_RUNTIME_DIR="$work/run"
mkdir -p "$work/project" "$XDG_RUNTIME_DIR"
cp "$here"/../core_client.gd "$here"/*.gd "$work/project/"
printf 'config_version=5\n[application]\nconfig/name="core client test"\n' >"$work/project/project.godot"

# A script that cannot be read or dies leaves Godot running: the time limit ends it,
# and the last line has to be there.
"${time_limit[@]}" 180 "$godot" --headless --path "$work/project" --script "res://$script" 2>&1 | tee "$work/output"
grep -q '^DONE$' "$work/output" || { echo "the script did not come to its end" >&2; exit 1; }
if grep -q 'SCRIPT ERROR' "$work/output"; then echo "there were script errors" >&2; exit 1; fi
