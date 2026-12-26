#!/usr/bin/env bash
# Compiles every script and prints what does not parse.
here="$(cd "$(dirname "$0")/../.." && pwd)"
. "$here/engine.sh"
godot="$(godot_engine)" || exit 2
"$godot" --headless --path "$here" --import >/dev/null 2>&1
"${time_limit[@]}" 120 "$godot" --headless --path "$here" res://ui/tests/check.tscn 2>&1
