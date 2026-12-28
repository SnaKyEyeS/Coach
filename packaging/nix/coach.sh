#!@bash@
# Opens the app.
#   coach          your own data (~/.local/share/coach/) and Bluetooth devices
#   coach --demo   example data and simulated devices, thrown away on exit
# A background program of another build is replaced, unless that has a ride. ENGINE
# replaces the engine's options; by default it draws on the first graphics card.
set -euo pipefail
# Last, so that the system's own come first.
PATH="${PATH:+$PATH:}@tools@"

help_lines=2,6
. @out@/libexec/coach/launch.sh
coach_arguments "$@"
coach_announce

host=@out@/bin/coach-host
cli=@out@/bin/coach-cli
# The worlds and the starter workouts are the package's own, which the background program
# finds beside itself.
unset COACH_WORLDS_DIR COACH_STARTERS_DIR
# As godot/run.sh: the Mobile renderer on device 0, the integrated one where there are
# two, unless ENGINE says otherwise.
# shellcheck disable=SC2086
interface=(@interface@ --rendering-method mobile ${ENGINE:---gpu-index 0} -- --core=client ${interface_options[@]+"${interface_options[@]}"})
coach_start
