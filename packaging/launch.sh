# Sourced, not run: what the two launchers of the app share, `./coach` of a clone and
# the `coach` of the Nix package (packaging/nix/coach.sh). Each sets help_lines, the
# lines of its own header that --help prints, and before coach_start: host (coach-host),
# cli (the command line) and interface (the interface with its arguments).
# Written for bash 3.2 too, which is the bash of macOS.

# Sets demo, and interface_options: what goes on to the interface.
coach_arguments() {
	demo=
	interface_options=()
	local argument
	for argument in "$@"; do
		case "$argument" in
		--demo) demo=1 ;;
		--check) interface_options+=(--check) ;; # opens, waits for the first state, closes
		--sim) echo "coach: simulated devices come only with --demo" >&2 && exit 2 ;;
		-h | --help) sed -n "${help_lines}s/^# \{0,1\}//p" "$0" && exit 0 ;;
		*) echo "coach: unknown argument $argument (see --help)" >&2 && exit 2 ;;
		esac
	done
}

# Says whose data and which devices.
coach_announce() {
	if [ -n "$demo" ]; then
		echo "coach --demo: example data, simulated devices. The coach is your real Claude Code, on your subscription, if it is signed in."
	elif [ -n "${COACH_SIMULATED:-}" ]; then
		echo "coach: COACH_SIMULATED is set; simulated devices never ride into your own data. Use --demo." >&2
		exit 2
	else
		# Where coach-store looks (data_dir.rs).
		local data="$HOME/.local/share/coach"
		[ "$(uname)" != Darwin ] || data="$HOME/Library/Application Support/Coach"
		[ -z "${XDG_DATA_HOME:-}" ] || data="$XDG_DATA_HOME/coach"
		echo "coach: your data in ${COACH_DATA_DIR:-$data}, Bluetooth devices."
	fi
}

# Has a background program of this build run and becomes the interface; with --demo
# on data of its own, which goes when it ends. Does not return.
coach_start() {
	echo "coach: starting the background program..."
	if [ -z "$demo" ]; then
		# The host ends by itself when nobody needs it, and never during a ride.
		exec "$host" launch -- "${interface[@]}"
	fi

	local tmp="${TMPDIR:-/tmp}"
	work="$(mktemp -d "${tmp%/}/coach-demo.XXXXXXXX")"
	export COACH_DATA_DIR="$work/data"
	trap coach_clean_up EXIT
	trap 'exit 130' INT TERM HUP
	echo "coach: making the example data..."
	"$cli" demo --sim "$COACH_DATA_DIR" >/dev/null
	"$host" --sim launch -- "${interface[@]}"
	exit
}

coach_clean_up() {
	# This host serves data that is about to go.
	"$cli" host stop >/dev/null 2>&1 || true
	rm -rf "$work"
}
