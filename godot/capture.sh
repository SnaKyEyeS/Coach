#!/usr/bin/env bash
# Renders every screen and state into .plans/ui-godot/ (or CAPTURE_DIR), from
# inside the engine: each picture is drawn in its own viewport.
#   ./capture.sh                                  everything
#   ./capture.sh --only=home,ride* --zooms=100 --sizes=1440x900
# The engine cannot draw with --headless, so on Linux it gets a display of its own,
# a headless Weston (from the PATH, else from nixpkgs): nothing shows on the screen.
# COACH_CAPTURE_HERE=1 draws on the current display instead, where a small window
# then appears; macOS has no Weston and always does.
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/engine.sh"
godot="$(godot_engine)" || exit 2
out="${CAPTURE_DIR:-$here/../.plans/ui-godot}"
mkdir -p "$out"
"$godot" --headless --path "$here" --import >/dev/null 2>&1
tmp="$(mktemp -d)"
log="$tmp/godot.log"
compositor=
trap '[ -n "$compositor" ] && kill "$compositor" 2>/dev/null && wait "$compositor"; rm -rf "$tmp"' EXIT
# On the current display the first card, the integrated one there; on the private one
# the engine's own choice, as not every card can present to it.
display=(--gpu-index 0)
if [ "$(uname)" = Linux ] && [ -z "${COACH_CAPTURE_HERE:-}" ]; then
	weston="$(command -v weston)" || weston="$(nix build --inputs-from "$here/.." --no-link \
		--print-out-paths 'nixpkgs#weston^out')/bin/weston"
	[ -x "$weston" ] || { echo "capture: no weston; COACH_CAPTURE_HERE=1 opens a window instead" >&2; exit 2; }
	env -u DISPLAY -u WAYLAND_DISPLAY "$weston" --backend=headless --renderer=gl --xwayland \
		--socket="coach-capture-$$" --width=1920 --height=1200 --idle-time=0 >"$tmp/weston.log" 2>&1 &
	compositor=$!
	number=
	for _ in $(seq 100); do
		number="$(grep -o 'listening on display :[0-9]*' "$tmp/weston.log" | grep -o ':[0-9]*$')" && break
		sleep 0.1
	done
	[ -n "$number" ] || { cat "$tmp/weston.log" >&2; exit 2; }
	unset WAYLAND_DISPLAY
	export DISPLAY="$number"
	display=(--display-driver x11)
fi
# shellcheck disable=SC2086
"${time_limit[@]}" 900 "$godot" --path "$here" ${display[@]+"${display[@]}"} --rendering-method mobile \
  ${ENGINE:-} --disable-vsync --resolution 320x200 res://ui/dev/capture.tscn -- \
  --core=fixture --out="$out" "$@" >"$log" 2>&1
status=$?
grep -E "capture:|ERROR|Parse Error" "$log"
grep -qE "SCRIPT ERROR|Parse Error|^ERROR:" "$log" && exit 1
exit "$status"
