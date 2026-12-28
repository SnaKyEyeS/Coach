#!/usr/bin/env bash
# check_ground.gd with a renderer and no window on any screen: a headless weston
# of its own, stopped again by its process id. Arguments go to check_ground.gd,
# and its exit code is this one's: 0 nothing found, 1 found, 2 NOT LOOKED AT (or
# the run itself failed). GODOT and WESTON name the two if already built.
set -uo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
weston="${WESTON:-$(nix build --no-link --print-out-paths 'nixpkgs#weston^out')/bin/weston}"
socket="check-ground-$$"
log="$(mktemp)"
"$weston" --backend=headless --renderer=gl --socket="$socket" --idle-time=0 >"$log" 2>&1 &
server=$!
trap 'kill "$server" 2>/dev/null; wait "$server" 2>/dev/null; rm -f "$log"' EXIT
for _ in $(seq 50); do
	[ -S "$XDG_RUNTIME_DIR/$socket" ] && break
	sleep 0.2
done
if [ ! -S "$XDG_RUNTIME_DIR/$socket" ]; then
	cat "$log"
	echo "check_ground: NOT LOOKED AT: no weston"
	exit 2
fi
# The engine can hang as it quits under weston, after all is said: once the
# last line is out it has half a minute, and the line gives the exit code.
# The hour is against a script that never gets there, not a measure.
said="$(mktemp)"
WAYLAND_DISPLAY="$socket" "$godot" --display-driver wayland --rendering-method mobile \
	--audio-driver Dummy --path "$here/harness" -s tools/check_ground.gd -- "$@" >"$said" 2>&1 &
engine=$!
tail -n +1 -f --pid="$engine" "$said" &
last='^[0-9]+ worlds: [0-9]+ stretches found, [0-9]+ not looked at$'
waited=0
after=0
while kill -0 "$engine" 2>/dev/null; do
	grep -qE "$last" "$said" && after=$((after + 1))
	if [ "$after" -gt 30 ] || [ "$waited" -gt 3600 ]; then
		kill -9 "$engine"
		break
	fi
	sleep 1
	waited=$((waited + 1))
done
wait "$engine" 2>/dev/null
status=$?
read -r found missed < <(grep -E "$last" "$said" | tail -1 | awk '{print $3, $6}')
rm -f "$said"
if [ -z "${missed:-}" ]; then
	echo "check_ground: NOT LOOKED AT: the run did not finish ($status)"
	exit 2
fi
[ "$missed" -gt 0 ] && exit 2
[ "$found" -gt 0 ] && exit 1
exit 0
