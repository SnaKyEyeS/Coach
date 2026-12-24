#!/usr/bin/env bash
# Runs the interface. Engine options go in ENGINE, app options are the arguments:
#   ./run.sh --core=fixture
#   ./run.sh --core=fixture --ride --world
here="$(cd "$(dirname "$0")" && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
# Godot run like this does not look for new scripts itself: imported again
# whenever one is newer than the last import (the worlds are behind links).
cache="$here/.godot/global_script_class_cache.cfg"
if [ ! -f "$cache" ] || [ -n "$(find -L "$here" -name '*.gd' -newer "$cache" -print -quit)" ]; then
	"$godot" --headless --path "$here" --import >/dev/null
	touch "$cache"
fi
# The Mobile renderer on device 0, the Intel GPU on this laptop, unless ENGINE says otherwise.
# shellcheck disable=SC2086
exec "$godot" --path "$here" --rendering-method mobile ${ENGINE:---gpu-index 0} -- "$@"
