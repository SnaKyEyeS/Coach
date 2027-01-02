#!/usr/bin/env bash
# An unattended long run of the whole app, to find leaks, drift and faults that only hours
# of use show (docs/soak-run.md):
#   godot/soak.sh --hours 6 --out <folder>
#   godot/soak.sh --minutes 10 --out <folder>      the same, small
#   ... --seed N --ride-seconds 120:360 --warmup-minutes 15 --keep
# Needs `coach-host` and `coach` of the debug build (COACH_HOST and COACH name others) and
# python3. Data is temporary, devices are simulated, the coach is `ui/dev/fake_agent.sh`,
# intervals.icu is a stand-in, and it all runs where there is no network (`unshare`). The
# interface draws into a headless Weston (from the PATH, else from nixpkgs), so nothing
# shows on the screen; SOAK_NO_DRAW=1 runs the engine without drawing at all.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
# A host that is started here reaches this computer and nothing else.
export COACH_LOOPBACK_ONLY=1
. "$here/engine.sh"
godot="$(godot_engine)" || exit 2
host="${COACH_HOST:-$here/../target/debug/coach-host}"
coach="${COACH:-$here/../target/debug/coach}"
for program in "$host" "$coach"; do
	[ -x "$program" ] || { echo "soak: no $program: cargo build -p coach-host -p coach-cli" >&2; exit 2; }
done
command -v python3 >/dev/null || { echo "soak: needs python3" >&2; exit 2; }

if [ -z "${COACH_SOAK_ISOLATED:-}" ]; then
	unshare -rn true 2>/dev/null || { echo "soak: cannot cut the network (unshare -rn): Linux only" >&2; exit 2; }
	weston=
	if [ -z "${SOAK_NO_DRAW:-}" ]; then
		# Looked up before the network is cut, where it may have to be fetched.
		weston="$(command -v weston)" || weston="$(nix build --inputs-from "$here/.." --no-link \
			--print-out-paths 'nixpkgs#weston^out')/bin/weston"
		[ -x "$weston" ] || { echo "soak: no weston; SOAK_NO_DRAW=1 runs without drawing" >&2; exit 2; }
	fi
	GODOT="$godot" SOAK_WESTON="$weston" COACH_SOAK_ISOLATED=1 \
		exec unshare -rn bash -c 'ip link set lo up && exec "$0" "$@"' "$here/soak.sh" "$@"
fi

# NVIDIA's driver crashed the engine in a headless Weston (Xid 69): where Mesa's driver for
# an integrated card is beside it, that one draws, unless the caller has chosen.
icd=/run/opengl-driver/share/vulkan/icd.d
if [ -z "${VK_DRIVER_FILES:-}" ] && [ -f "$icd/nvidia_icd.json" ] && [ -f "$icd/intel_icd.x86_64.json" ]; then
	export VK_DRIVER_FILES="$icd/intel_icd.x86_64.json"
	export __EGL_VENDOR_LIBRARY_FILENAMES=/run/opengl-driver/share/glvnd/egl_vendor.d/50_mesa.json
fi

tmp="$(mktemp -d /tmp/coach-soak-display.XXXXXXXX)"
compositor=
trap '[ -z "$compositor" ] || { kill "$compositor" 2>/dev/null; wait "$compositor" 2>/dev/null; } || true; rm -rf "$tmp"' EXIT
if [ -n "${SOAK_WESTON:-}" ]; then
	mkdir -m 700 "$tmp/run"
	env -u DISPLAY -u WAYLAND_DISPLAY XDG_RUNTIME_DIR="$tmp/run" "$SOAK_WESTON" --backend=headless \
		--renderer=gl --socket=soak --width=1920 --height=1200 --idle-time=0 >"$tmp/weston.log" 2>&1 &
	compositor=$!
	for _ in $(seq 100); do
		[ -S "$tmp/run/soak" ] && break
		sleep 0.1
	done
	[ -S "$tmp/run/soak" ] || { cat "$tmp/weston.log" >&2; exit 2; }
	unset DISPLAY
	export WAYLAND_DISPLAY="$tmp/run/soak"
	engine="--display-driver wayland --audio-driver Dummy --gpu-index 0"
else
	unset DISPLAY WAYLAND_DISPLAY
	engine="--headless"
fi
"${time_limit[@]}" 300 "$godot" --headless --path "$here" --import >"$tmp/import.log" 2>&1 ||
	{ cat "$tmp/import.log" >&2; exit 2; }
status=0
python3 -B "$here/ui/dev/soak/soak.py" --godot "$godot" --host "$host" --cli "$coach" \
	--engine="$engine" "$@" || status=$?
exit "$status"
