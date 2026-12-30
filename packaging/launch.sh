# Sourced, not run: what the two launchers of the app share, `./coach` of a clone and
# the `coach` of the Nix package (packaging/nix/coach.sh). Each sets help_lines, the
# lines of its own header that --help prints, and before coach_start: host (coach-host),
# cli (the command line) and the function coach_interface, which sets interface (the
# interface with its arguments) for the card named by COACH_CARD, if that is set.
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
		echo "coach: your data in $(coach_data_dir), Bluetooth devices."
	fi
}

# Where coach-store looks (data_dir.rs).
coach_data_dir() {
	local data="$HOME/.local/share/coach"
	[ "$(uname)" != Darwin ] || data="$HOME/Library/Application Support/Coach"
	[ -z "${XDG_DATA_HOME:-}" ] || data="$XDG_DATA_HOME/coach"
	printf '%s\n' "${COACH_DATA_DIR:-$data}"
}

# The card number in the file $1; nothing if it holds none.
coach_card_in() {
	local number=
	[ ! -f "$1" ] || read -r number <"$1" || true
	case "$number" in
	[0-9]) printf '%s\n' "$number" ;;
	esac
}

# Whether the interface ended of a fault of its own, by its exit status: not after a
# window that was closed (0), nor when it was ended from outside (SIGHUP, SIGINT, SIGTERM,
# and SIGKILL, with which godot/ui/quit.gd ends a quit that hangs), nor when coach-host or
# godot/run.sh never got as far as the engine (69).
coach_has_failed() {
	case "$1" in
	0 | 69 | 129 | 130 | 137 | 143) return 1 ;;
	esac
}

# Starts the background program, with the options given, and runs the interface until it
# ends. The graphics card it is on follows from the quality of the worlds: the background
# program leaves the number to start on in <data>/graphics-card, and asks for another
# start with <data>/graphics-card-restart. An interface that fails without having told its
# card (<data>/graphics-card-untold is still there) on another number than 0, and then
# comes up on 0, cannot run on that card: the background program is told of it
# (graphics-card-failed). A window that is closed, however early, says nothing of a card
# (crates/coach-app-core/src/graphics.rs). The card is left alone with ENGINE, which
# names the engine's options, and on macOS, where there is one.
coach_run() {
	local data card next status starts=0 given_up=
	if [ -n "${ENGINE:-}" ] || [ "$(uname)" = Darwin ]; then
		unset COACH_CARD
		coach_interface
		"$host" "$@" launch -- "${interface[@]}"
		return
	fi
	data="$(coach_data_dir)"
	card="$(coach_card_in "$data/graphics-card")"
	card="${card:-0}"
	while :; do
		rm -f "$data/graphics-card-restart"
		[ ! -d "$data" ] || : >"$data/graphics-card-untold"
		export COACH_CARD="$card"
		coach_interface
		status=0
		"$host" "$@" launch -- "${interface[@]}" || status=$?
		starts=$((starts + 1))
		next="$(coach_card_in "$data/graphics-card-restart")"
		rm -f "$data/graphics-card-restart"
		if [ -n "$given_up" ] && [ -f "$data/graphics-card-untold" ]; then
			# Nothing came up on card 0 either: it was not that card's doing.
			rm -f "$data/graphics-card-failed"
			echo "$given_up" >"$data/graphics-card"
		fi
		given_up=
		if [ -z "$next" ] && [ "$card" != 0 ] && [ -f "$data/graphics-card-untold" ] &&
			coach_has_failed "$status"; then
			given_up="$card"
			echo "$card" >"$data/graphics-card-failed"
			echo 0 >"$data/graphics-card"
			echo "coach: nothing came up on graphics card $card; starting on card 0..." >&2
			next=0
		fi
		# Whatever is asked, it is not started without end.
		if [ -z "$next" ] || [ "$starts" -ge 8 ]; then
			rm -f "$data/graphics-card-untold"
			return "$status"
		fi
		card="$next"
	done
}

# Has a background program of this build run and becomes the interface; with --demo
# on data of its own, which goes when it ends. Does not return.
coach_start() {
	echo "coach: starting the background program..."
	if [ -z "$demo" ]; then
		# The host ends by itself when nobody needs it, and never during a ride.
		coach_run
		exit
	fi

	local tmp="${TMPDIR:-/tmp}"
	work="$(mktemp -d "${tmp%/}/coach-demo.XXXXXXXX")"
	export COACH_DATA_DIR="$work/data"
	trap coach_clean_up EXIT
	trap 'exit 130' INT TERM HUP
	echo "coach: making the example data..."
	"$cli" demo --sim "$COACH_DATA_DIR" >/dev/null
	coach_run --sim
	exit
}

coach_clean_up() {
	# This host serves data that is about to go.
	"$cli" host stop >/dev/null 2>&1 || true
	rm -rf "$work"
}
