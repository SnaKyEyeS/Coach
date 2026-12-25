#!/usr/bin/env bash
# Headless tests of the interface. Non-zero on any failed check, on any script
# error the engine prints, and if the engine does not finish.
#   ./run-tests.sh            all
#   ./run-tests.sh ride       the files with "ride" in their name
here="$(cd "$(dirname "$0")" && pwd)"
godot="${GODOT:-$(nix build --no-link --print-out-paths 'nixpkgs#godot_4^out')/bin/godot}"
log="$(mktemp)"
trap 'rm -f "$log"' EXIT
timeout 120 "$godot" --headless --path "$here" --import >"$log" 2>&1
if grep -q "SCRIPT ERROR" "$log"; then
  grep -A2 "SCRIPT ERROR" "$log"
  exit 1
fi
timeout 900 "$godot" --headless --path "$here" res://ui/tests/run.tscn -- --core=fixture ${1:+--only=$1} >"$log" 2>&1
status=$?
cat "$log"
if grep -qE "SCRIPT ERROR|Parse Error|^ERROR:" "$log"; then
  echo "run-tests: the engine reported errors" >&2
  exit 1
fi
if ! grep -qE "^[0-9]+ passed, 0 failed" "$log"; then
  echo "run-tests: failed (status $status)" >&2
  exit 1
fi
exit "$status"
