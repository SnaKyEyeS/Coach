#!/usr/bin/env bash
# One still of every world (shot $2, default 1) into DIR, to compare before and
# after a change in core/. Usage: tools/stills.sh DIR [SHOTS]
here="$(cd "$(dirname "$0")/.." && pwd)"
dir="$(mkdir -p "$1" && cd "$1" && pwd)"
for w in "$here"/worlds/*/; do
	timeout 200 "$here/run.sh" --world "$(basename "$w")" --capture "$dir" --shots "${2:-1}" 2>&1 |
		grep -E -A3 "SCRIPT ERROR|SHADER ERROR|^saved" | grep -v "PagedAllocator\|RID\|leaked"
done
