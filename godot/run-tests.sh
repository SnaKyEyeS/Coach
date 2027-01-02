#!/usr/bin/env bash
# Headless tests of the interface. Non-zero on any failed check, on any script
# error the engine prints, and if the engine does not finish.
#   ./run-tests.sh            all
#   ./run-tests.sh ride       the files with "ride" in their name
# COACH_TEST_LIMIT is the seconds one test may take (30), for a slow machine.
# Each test has that limit of its own; the limit on the whole run below is only
# for an engine that does not end, and is far above what a slow machine needs
# (600 tests took about 900 s on the slowest machine that runs them).
here="$(cd "$(dirname "$0")" && pwd)"
# A host that is started here reaches this computer and nothing else.
export COACH_LOOPBACK_ONLY=1
. "$here/engine.sh"
godot="$(godot_engine)" || exit 2
log="$(mktemp)"
trap 'rm -f "$log"' EXIT
"${time_limit[@]}" 120 "$godot" --headless --path "$here" --import >"$log" 2>&1
if grep -q "SCRIPT ERROR" "$log"; then
  grep -A2 "SCRIPT ERROR" "$log"
  exit 1
fi
# Every script loads, the development tools' too, which no test runs.
if ! "${time_limit[@]}" 120 "$godot" --headless --path "$here" res://ui/tests/check.tscn >"$log" 2>&1; then
  grep -E -A2 "BROKEN|SCRIPT ERROR|Parse Error|^check:" "$log"
  echo "run-tests: a script does not load" >&2
  exit 1
fi
"${time_limit[@]}" 2400 "$godot" --headless --path "$here" res://ui/tests/run.tscn -- --core=fixture ${COACH_TEST_LIMIT:+--limit=$COACH_TEST_LIMIT} ${1:+--only=$1} >"$log" 2>&1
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
