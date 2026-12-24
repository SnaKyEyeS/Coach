#!/usr/bin/env bash
# Usage: ./build.sh <candidate>   (release build, memory-capped, -j 4)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/$1"
CARGO_TARGET_DIR="$here/target" systemd-run --user --scope -q -p MemoryMax=8G \
  nix develop "$here/../.." -c cargo build --release -j 4 "${@:2}"
