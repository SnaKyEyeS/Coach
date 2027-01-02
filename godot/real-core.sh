#!/usr/bin/env bash
# The interface against the real core on simulated devices and example data:
#   godot/real-core.sh
# Needs `coach-host` and `coach` of the debug build (COACH_HOST and COACH name
# others). Data and sockets are temporary; pictures go to CAPTURE_DIR, else to
# .plans/ui-godot/real-core. A window opens for some seconds.
# The coach is a stand-in (`ui/dev/fake_agent.sh`), put first on the PATH with a home of
# its own: no real agent and no subscription is used. It all runs
# where there is no network (`unshare`), so that nothing can leave this computer:
# only there is it given a made-up account of intervals.icu.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# A host that is started here reaches this computer and nothing else.
export COACH_LOOPBACK_ONLY=1
. "$here/engine.sh"
godot="$(godot_engine)" || exit 2
host="${COACH_HOST:-$here/../target/debug/coach-host}"
coach="${COACH:-$here/../target/debug/coach}"
out="${CAPTURE_DIR:-$here/../.plans/ui-godot/real-core}"
for program in "$host" "$coach"; do
	[ -x "$program" ] || { echo "no $program: cargo build -p coach-host -p coach-cli" >&2; exit 2; }
done

if [ -z "${COACH_ISOLATED:-}" ] && unshare -rn true 2>/dev/null; then
	GODOT="$godot" COACH_ISOLATED=1 exec unshare -rn bash -c 'ip link set lo up && exec "$0" "$@"' "$here/real-core.sh" "$@"
fi

work="$(mktemp -d)"
end_host() {
	# The host that was started here says who it is in its lock.
	lock="$work/data/host.lock"
	[ -e "$lock" ] && kill "$(sed 's/.*"pid":\([0-9]*\).*/\1/' "$lock")" 2>/dev/null || true
	sleep 1
	rm -rf "$work"
}
trap end_host EXIT
mkdir -p "$work/run" "$work/home" "$work/bin" "$out"
# The walk takes it away to see what is said without it.
"$here/ui/dev/fake_agent.sh" "$work/bin"
[ -x "$work/bin/claude-agent-acp" ] || { echo "no stand-in agent: a real one could be run" >&2; exit 2; }
# No other agent on the PATH, also while the stand-in is away.
path="$work/bin:$(printf '%s' "$PATH" | tr : '\n' | while read -r dir; do [ -x "$dir/claude-agent-acp" ] || printf '%s:' "$dir"; done)"
"$coach" demo --sim "$work/data" >/dev/null

[ -f "$here/.godot/global_script_class_cache.cfg" ] || "$godot" --headless --path "$here" --import >/dev/null 2>&1
HOME="$work/home" COACH_WORLDS_DIR="$here/world/worlds" PATH="$path" COACH_FAKE="$work/bin/claude-agent-acp" COACH_HOST="$host" COACH_SIMULATED=1 "${time_limit[@]}" 900 "$godot" --path "$here" --rendering-method mobile \
	--gpu-index 0 --disable-vsync --resolution 320x200 res://ui/dev/real_core.tscn -- --core=fixture \
	"--data=$work/data" "--runtime=$work/run" "--out=$out" 2>&1 | tee "$work/log"
grep -qE '^real-core: .* DONE$' "$work/log"
! grep -qE 'SCRIPT ERROR|Parse Error' "$work/log"
