extends SceneTree
## What the client costs during a ride, at 60 frames a second:
##   godot/core/tests/run.sh measure.gd
## It also prints when each live state was told, which `cargo test -p coach-host --test
## measure` compares with when the state was made.

const Client := preload("res://core_client.gd")
const SECONDS := 30.0

var client: Client
var changes := {}
var frame_usec: Array[int] = []


func _initialize() -> void:
	Engine.max_fps = 60
	run()


func run() -> void:
	client = Client.new()
	client.changed.connect(_on_changed)
	root.add_child(client)
	# Called from here instead, to be timed.
	client.set_process(false)
	process_frame.connect(_time_client)
	await until(func() -> bool: return client.status() == "ready")
	if client.state("ride").ride == "idle":
		await client.send({"fill_with_demo": null})
		await client.send({"choose": {"ride": "free"}})
		await until(func() -> bool: return client.state("preparation").preparation.can_start)
		await client.send({"start_ride": null})
	await until(func() -> bool:
		var ride: Variant = client.state("live_ride").live_ride.ride
		return ride is Dictionary and ride.progress == "riding"
	)
	var host := int(JSON.parse_string(FileAccess.get_file_as_string(
		OS.get_environment("COACH_DATA_DIR").path_join("host.lock"))).pid)
	changes.clear()
	frame_usec.clear()
	var before := [cpu(host), cpu(OS.get_process_id()), Engine.get_process_frames()]
	var start := Time.get_ticks_msec()
	await create_timer(SECONDS).timeout
	var seconds := (Time.get_ticks_msec() - start) / 1000.0
	# A tick of the kernel's count is 10 ms.
	print("host        %.1f %% of a core" % ((cpu(host) - before[0]) / seconds))
	print("this client %.1f %% of a core, Godot included" % (
		(cpu(OS.get_process_id()) - before[1]) / seconds))
	print("frames      %.1f a second" % ((Engine.get_process_frames() - before[2]) / seconds))
	frame_usec.sort()
	print("in a frame  %d us at the median, %d us at 99 %%, %d us at most" % [
		frame_usec[frame_usec.size() / 2], frame_usec[frame_usec.size() * 99 / 100],
		frame_usec[-1],
	])
	for area: String in changes:
		print("%-12s%.1f a second, %d bytes" % [
			area, changes[area] / seconds, JSON.stringify(client.state(area)).length(),
		])
	print("DONE")
	quit()


func until(is_so: Callable) -> void:
	while not is_so.call():
		await process_frame


func _time_client() -> void:
	var start := Time.get_ticks_usec()
	client._process(0.0)
	frame_usec.append(Time.get_ticks_usec() - start)


func _on_changed(area: String) -> void:
	changes[area] = changes.get(area, 0) + 1
	if area == "live_ride" and OS.has_environment("COACH_PRINT_CHANGES"):
		print("CHANGED %d %.6f" % [client.revision(area), Time.get_unix_time_from_system()])


## Time a process has had, in hundredths of a second.
func cpu(pid: int) -> int:
	var stat := FileAccess.open("/proc/%d/stat" % pid, FileAccess.READ)
	var fields := stat.get_line().get_slice(") ", 1).split(" ")
	return int(fields[11]) + int(fields[12])
