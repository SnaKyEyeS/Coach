#!/usr/bin/env bash
# The interface against the real core on simulated devices and example data:
#   godot/real-core.sh
# Needs `coach-host` and `coach` of the debug build (COACH_HOST and COACH name
# others). Data and sockets are temporary; pictures go to CAPTURE_DIR, else to
# .plans/ui-godot/real-core. A window opens for some seconds.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
host="${COACH_HOST:-$here/../target/debug/coach-host}"
coach="${COACH:-$here/../target/debug/coach}"
out="${CAPTURE_DIR:-$here/../.plans/ui-godot/real-core}"
for program in "$host" "$coach"; do
	[ -x "$program" ] || { echo "no $program: cargo build -p coach-host -p coach-cli" >&2; exit 2; }
done

work="$(mktemp -d)"
end_host() {
	# The host that was started here says who it is in its lock.
	lock="$work/data/host.lock"
	[ -e "$lock" ] && kill "$(sed 's/.*"pid":\([0-9]*\).*/\1/' "$lock")" 2>/dev/null || true
	sleep 1
	rm -rf "$work"
}
trap end_host EXIT
mkdir -p "$work/run" "$out"
"$coach" demo --sim "$work/data" >/dev/null

[ -f "$here/.godot/global_script_class_cache.cfg" ] || "$godot" --headless --path "$here" --import >/dev/null 2>&1
COACH_HOST="$host" COACH_SIMULATED=1 timeout 180 "$godot" --path "$here" --rendering-method mobile \
	--gpu-index 0 --disable-vsync --resolution 320x200 res://ui/dev/real_core.tscn -- --core=fixture \
	"--data=$work/data" "--runtime=$work/run" "--out=$out" 2>&1 | tee "$work/log"
grep -q '^real-core: DONE$' "$work/log"
! grep -qE 'SCRIPT ERROR|Parse Error' "$work/log"
