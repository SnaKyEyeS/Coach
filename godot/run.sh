#!/usr/bin/env bash
# Runs the interface. Engine options go in ENGINE, app options are the arguments:
#   ./run.sh --core=fixture
#   ./run.sh --core=fixture --ride --world
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/engine.sh"
godot="$(godot_engine)" || exit 1
# Godot run like this does not look for new scripts itself: imported again
# whenever one is newer than the last import (-L: the worlds' harness reaches them by links).
cache="$here/.godot/global_script_class_cache.cfg"
if [ ! -f "$cache" ] || [ -n "$(find -L "$here" -name '*.gd' -newer "$cache" -print -quit)" ]; then
	echo "coach: importing the interface (first start, or after a change)..."
	"$godot" --headless --path "$here" --import >/dev/null
	touch "$cache"
fi
echo "coach: opening the window..."
# The Mobile renderer on device 0, the Intel GPU on this laptop, unless ENGINE says otherwise.
# shellcheck disable=SC2086
exec "$godot" --path "$here" --rendering-method mobile ${ENGINE:---gpu-index 0} -- "$@"
