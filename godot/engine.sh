# Sourced, not run: by the scripts that need Godot, on Linux and on macOS.
#   godot_engine                          prints the Godot to use, else fails and says why
#   "${time_limit[@]}" SECONDS COMMAND... runs COMMAND, ended after that long
# Written for bash 3.2 too, which is the bash of macOS.

# What project.godot asks for. The flake's lock gives 4.7.2.
godot_series=4.7

# In this order: $GODOT as it is; a Godot of that series on the PATH or in /Applications;
# the one of the flake's lock, where there is nix.
godot_engine() {
	if [ -n "${GODOT:-}" ]; then
		printf '%s\n' "$GODOT"
		return 0
	fi
	local here candidate program version link lock
	for candidate in godot4 godot /Applications/Godot.app/Contents/MacOS/Godot; do
		program="$(command -v "$candidate")" || continue
		version="$("$program" --version 2>/dev/null)" || true
		case "$version" in
		"$godot_series".*)
			printf '%s\n' "$program"
			return 0
			;;
		esac
	done
	if ! command -v nix >/dev/null; then
		echo "coach: no Godot $godot_series found: install it, and name it with GODOT=... if it is not on the PATH" >&2
		return 1
	fi
	# The engine of the flake's lock, whatever nixpkgs the user has. Kept beside the
	# project's cache, as a root against garbage collection: asking nix takes seconds,
	# and may want the network. Asked again when the lock has changed.
	here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
	link="$here/.godot/engine"
	lock="$here/../flake.lock"
	if [ ! -x "$link/bin/godot" ] || ! cmp -s "$lock" "$link.lock"; then
		echo "coach: getting the graphics engine (once; a download may take some minutes)..." >&2
		mkdir -p "$here/.godot"
		nix build --inputs-from "$here/.." --out-link "$link" 'nixpkgs#godot_4^out' || return 1
		cp "$lock" "$link.lock"
	fi
	printf '%s\n' "$link/bin/godot"
}

# macOS has no `timeout`: GNU's under its other name, else perl's alarm, which is kept
# by the program that perl becomes.
if command -v timeout >/dev/null; then
	time_limit=(timeout)
elif command -v gtimeout >/dev/null; then
	time_limit=(gtimeout)
else
	time_limit=(perl -e 'alarm shift @ARGV; exec @ARGV or die "$ARGV[0]: $!\n"' --)
fi
