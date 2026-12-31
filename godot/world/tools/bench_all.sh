#!/usr/bin/env bash
# Benches every world, one engine at a time, on the Intel GPU at 1920x1080 with
# vsync off. Run it on a quiet machine.
#
#   tools/bench_all.sh [--seconds N] [--out FILE] [--no-interface] [WORLD...]
#
# Writes FILE (Markdown) and FILE's .csv under .plans/world/bench/.
# GODOT names the engine; without it, godot/engine.sh finds one.
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../../engine.sh"
GODOT="$(godot_engine)" || exit 2
export GODOT
exec python3 -I "$here/bench_all.py" "$@"
