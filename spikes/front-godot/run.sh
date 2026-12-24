#!/usr/bin/env bash
# Runs the spike with nixpkgs' Godot. Engine options in ENGINE, app options as
# arguments, e.g. ./run.sh --ui-screen ride
here="$(cd "$(dirname "$0")" && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
plex="$(nix build --no-link --print-out-paths nixpkgs#ibm-plex)"
mkdir -p "$here/godot/fonts"
for w in Regular Medium SemiBold; do
  [ -f "$here/godot/fonts/IBMPlexSans-$w.ttf" ] ||
    install -m644 "$(find -L "$plex" -name "IBMPlexSans-$w.ttf" | head -1)" "$here/godot/fonts/"
done
[ -f "$here/godot/.godot/extension_list.cfg" ] || "$godot" --headless --path "$here/godot" --import
# shellcheck disable=SC2086
exec "$godot" --path "$here/godot" --display-driver wayland ${ENGINE:---gpu-index 0} -- "$@"
