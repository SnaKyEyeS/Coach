extends RefCounted
## Sees to it that an app that is closing is gone soon. Godot 4.7.2 on Wayland
## can hang for good while it quits (~DisplayServerWayland joins its events
## thread, which stays in poll()), and quitting waits for the step of a world's
## build under way. No timer and no script thread lasts to the end of the engine,
## so a process of its own watches this one and ends it.
##
## Ending it there loses nothing: the interface holds no data of its own, the
## host has been left before, and a world's cache is written whole or not at all.

## What a quit that goes well needs is a quarter of a second. Under a tiling
## compositor the window stays until the process is gone.
const DEADLINE_S := 1.0


## Kills the process `pid` if it is still there after `seconds`. The watcher is
## gone as soon as the process is. Returns its own process id, -1 where there is
## none. The deadline is the clock's, whatever else the machine is doing.
static func watch(pid := OS.get_process_id(), seconds := DEADLINE_S) -> int:
	if OS.get_name() != "Linux":
		return -1
	var script := ("exec >/dev/null 2>&1 </dev/null; "
		+ "timeout %s tail -s 0.05 --pid=%d -f /dev/null || kill -9 %d") % [seconds, pid, pid]
	return OS.create_process("/bin/sh", ["-c", script])
