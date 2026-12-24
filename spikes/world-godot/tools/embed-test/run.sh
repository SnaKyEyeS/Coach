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
timeout 600 "$godot" --path "$build" --rendering-method mobile --gpu-index 0 --disable-vsync 2>&1 |
	grep -E -A3 "^ok|^FAIL|^RESULT|^shot|SCRIPT ERROR|SHADER ERROR|res://core|res://kits|res://worlds" || true
