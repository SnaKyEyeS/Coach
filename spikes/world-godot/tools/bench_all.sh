#!/usr/bin/env bash
# Benches every world, one engine at a time, on the Intel GPU at 1920x1080 with
# vsync off. Run it on a quiet machine.
#
#   tools/bench_all.sh [--seconds N] [--out FILE] [--no-interface] [WORLD...]
#
# Writes FILE (Markdown) and FILE's .csv under .plans/spikes/world-godot/bench/.
# GODOT names the engine; without it, nixpkgs#godot_4.
here="$(cd "$(dirname "$0")" && pwd)"
export GODOT="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
exec python3 -I "$here/bench_all.py" "$@"
