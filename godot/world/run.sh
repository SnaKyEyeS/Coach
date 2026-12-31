#!/usr/bin/env bash
# Runs a world. Engine options go in ENGINE, scene options are the arguments.
#   ./run.sh --world holloway --speed 8
#   ENGINE="--gpu-index 1" ./run.sh --capture /tmp/shots
here="$(cd "$(dirname "$0")" && pwd)"
. "$here/../engine.sh"
godot="$(godot_engine)" || exit 2
# The Mobile renderer on device 0, the Intel GPU on this laptop, unless ENGINE says otherwise.
# shellcheck disable=SC2086
exec "$godot" --path "$here/harness" --rendering-method mobile ${ENGINE:---gpu-index 0} -- "$@"
