#!/usr/bin/env bash
# All measurement runs, one after another. Run inside `nix develop ../..`.
# Arguments: the candidates (default: all).
cd "$(dirname "$0")"
all="${*:-gpui-readback gpui-patched gpui-ce-surface egui bevy slint}"
run() {
    echo "== $1 $2x$3 $5 $(date +%T) load $(cut -d' ' -f1 /proc/loadavg) cargo $(pgrep -c -x cargo)"
    python3 -I measure.py "$1" "target/release/spike-$1" "$2" "$3" "$4" "$5"
    sleep 3
}
for c in $all; do run "$c" 1920 1080 125 igpu; done
for c in $all; do run "$c" 1920 1200 125 igpu; done
for c in $all; do run "$c" 1920 1080 45 dgpu; done
