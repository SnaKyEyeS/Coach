#!/usr/bin/env bash
# What a level or a candidate for "high" costs on the NVIDIA card: every world,
# 1440p and 1080p, in an invisible compositor of its own. One run on a quiet,
# cool machine decides; a figure taken with a slowed clock is marked INVALID.
#
#   tools/bench_high.sh [--worlds a,b] [--levels medium,high,...] [--sizes 2560x1440]
#                       [--places 2] [--seconds 6] [--out FILE]
#
# GODOT names the engine and WESTON the compositor's package; without them,
# godot/engine.sh finds an engine, and nixpkgs#weston is taken.
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../../engine.sh"
GODOT="$(godot_engine)" || exit 2
export GODOT
export WESTON="${WESTON:-$(nix build --no-link --print-out-paths 'nixpkgs#weston^out')}"
exec python3 -I "$here/bench_high.py" "$@"
