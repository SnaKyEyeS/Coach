#!/usr/bin/env bash
# Fails if objects are still alive when the engine exits after building two
# worlds (or those named). GODOT names the engine.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths nixpkgs#godot_4^out)/bin/godot}"
log="$(mktemp)"
trap 'rm -f "$log"' EXIT
# macOS has no `timeout`: perl's alarm, kept by the program that perl becomes.
if command -v timeout >/dev/null; then
	limit=(timeout)
else
	limit=(perl -e 'alarm shift @ARGV; exec @ARGV or die "$ARGV[0]: $!\n"' --)
fi
if ! "${limit[@]}" 300 "$godot" --headless --verbose --path "$here/harness" -s tools/check_leaks.gd -- "$@" >"$log" 2>&1; then
	tail -20 "$log"
	echo "leaks: the run failed"
	exit 1
fi
left=$(grep -c "^Leaked instance" "$log" || true)
if [ "$left" != 0 ] || grep -q "leaked at exit\|still in use at exit" "$log"; then
	grep "^Leaked instance\|leaked at exit\|still in use" "$log" | head -8
	echo "leaks: $left objects left at exit"
	exit 1
fi
echo "leaks: none"
