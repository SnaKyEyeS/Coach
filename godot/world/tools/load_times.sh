#!/usr/bin/env bash
# Fills each world's geometry cache, then times a cached start to the first
# frame. Usage: tools/load_times.sh [GODOT_BINARY] [WORLD...]
godot="${1:-$GODOT}"; shift || true
cd "$(dirname "$0")/.."
worlds="${*:-$(for f in worlds/*/world.gd; do basename "$(dirname "$f")"; done)}"
for w in $worlds; do
	p=$(timeout 300 "$godot" --headless --path harness -- --world "$w" --prepare 2>&1 | grep -o "in [0-9.]* s" | tail -1)
	t=$(timeout 100 ./run.sh --world "$w" --speed 5 --from 0 --capture "/tmp/wg-load" --shots 1 2>&1 | grep -E "first frame|^built" | tr '\n' ' ')
	echo "$w: prepared $p; cached: $t"
done
