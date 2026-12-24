#!/usr/bin/env bash
# The behaviour of the interface against the real host with simulated devices,
# without a window: `ui/tests/real/`. Needs the debug `coach-host` (COACH_HOST
# names another).
#   ./real-tests.sh          all
#   ./real-tests.sh ride     the files with "ride" in their name
# Data and sockets are temporary. The coach is `ui/dev/fake_claude`, with a home
# of its own, and all of it runs where there is no network.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
export COACH_HOST="${COACH_HOST:-$here/../target/debug/coach-host}"
[ -x "$COACH_HOST" ] || { echo "no $COACH_HOST: cargo build -p coach-host" >&2; exit 2; }
if [ -z "${COACH_ISOLATED:-}" ] && unshare -rn true 2>/dev/null; then
	GODOT="$godot" COACH_ISOLATED=1 exec unshare -rn bash -c 'ip link set lo up && exec "$0" "$@"' "$here/real-tests.sh" "$@"
fi

work="$(mktemp -d)"
end_hosts() {
	# Every host that was started here says who it is in its lock.
	for lock in "$work"/data/*/host.lock; do
		[ -e "$lock" ] || continue
		kill "$(sed 's/.*"pid":\([0-9]*\).*/\1/' "$lock")" 2>/dev/null || true
	done
	sleep 1
	rm -rf "$work"
}
trap end_hosts EXIT
mkdir -p "$work/run" "$work/home" "$work/bin" "$work/data"
cp "$here/ui/dev/fake_claude/claude" "$work/bin/claude"
[ -x "$work/bin/claude" ] || { echo "no fake claude: the real one would be run" >&2; exit 2; }
path="$work/bin:$(printf '%s' "$PATH" | tr : '\n' | while read -r dir; do [ -x "$dir/claude" ] || printf '%s:' "$dir"; done)"

timeout 120 "$godot" --headless --path "$here" --import >"$work/log" 2>&1
status=0
env HOME="$work/home" XDG_RUNTIME_DIR="$work/run" XDG_DATA_HOME="$work/home/share" PATH="$path" \
	COACH_FAKE="$work/bin/claude" COACH_SIMULATED=1 COACH_TEST_ROOT="$work/data" \
	COACH_WORLDS_DIR="$here/../spikes/world-godot/worlds" \
	timeout 600 "$godot" --headless --path "$here" res://ui/tests/run.tscn -- --core=fixture \
	--dir=res://ui/tests/real --limit=120 ${1:+--only=$1} >"$work/log" 2>&1 || status=$?
# The engine reports a socket nobody listens at, which the tests make on purpose.
grep -v -A4 "Connection to remote host failed" "$work/log" || true
if grep -qE "SCRIPT ERROR|Parse Error" "$work/log"; then
	echo "real-tests: the engine reported errors" >&2
	exit 1
fi
grep -qE "^[0-9]+ passed, 0 failed" "$work/log" || { echo "real-tests: failed (status $status)" >&2; exit 1; }
exit "$status"
