#!/bin/sh
# A world, then another, then the end: the engine has to end by itself and leave
# no object behind. Run it where the engine has a display to draw on (off screen:
# a headless compositor); GODOT names the engine, further arguments go to it.
cd "$(dirname "$0")/../.." || exit 1
: "${GODOT:=godot}"
log=$(mktemp) || exit 1
failed=0
for at in ready building; do
	timeout 120 "$GODOT" --verbose "$@" --path . res://ui/dev/worlds_exit.tscn -- --at="$at" >"$log" 2>&1
	code=$?
	if [ "$code" -ne 0 ] || ! grep -q "worlds_exit: ending" "$log" \
			|| grep -qE "instances were leaked|Leaked instance" "$log"; then
		failed=1
		echo "$at: FAILED (exit $code)"
		grep -E "worlds_exit:|leaked|Leaked|ERROR" "$log" | head -60
	else
		echo "$at: ok"
	fi
done
rm -f -- "${log:?}"
exit "$failed"
