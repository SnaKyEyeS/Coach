#!/usr/bin/env bash
# Compiles every script and prints what does not parse.
here="$(cd "$(dirname "$0")/../.." && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
"$godot" --headless --path "$here" --import >/dev/null 2>&1
timeout 120 "$godot" --headless --path "$here" res://ui/tests/check.tscn 2>&1
