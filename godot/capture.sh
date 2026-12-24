#!/usr/bin/env bash
# Renders every screen and state into .plans/ui-godot/ (or CAPTURE_DIR), from
# inside the engine: each picture is drawn in its own viewport, so the small
# window that appears meanwhile does not matter.
#   ./capture.sh                                  everything
#   ./capture.sh --only=home,ride* --zooms=100 --sizes=1440x900
here="$(cd "$(dirname "$0")" && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
out="${CAPTURE_DIR:-$here/../.plans/ui-godot}"
mkdir -p "$out"
"$godot" --headless --path "$here" --import >/dev/null 2>&1
log="$(mktemp)"
trap 'rm -f "$log"' EXIT
# shellcheck disable=SC2086
timeout 900 "$godot" --path "$here" --rendering-method mobile ${ENGINE:---gpu-index 0} \
  --disable-vsync --resolution 320x200 res://ui/dev/capture.tscn -- --core=fixture --out="$out" "$@" >"$log" 2>&1
status=$?
grep -E "capture:|ERROR|Parse Error" "$log"
grep -qE "SCRIPT ERROR|Parse Error|^ERROR:" "$log" && exit 1
exit "$status"
