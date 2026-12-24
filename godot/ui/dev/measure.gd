extends Node
## Measures what the running interface costs, then quits:
##   ./run.sh --core=fixture --measure=idle         the window with the home screen at rest
##   ./run.sh --core=fixture --measure=ride         a replayed ride, drawn at 1920 by 1080
##   ./run.sh --core=fixture --measure=ride-world   the same over a world, also paused;
##                                                 frames are then not held back
## `--world-layout=compact` and `--quality=igpu` choose what is measured.
## Added by `main.gd`. Under a tiling compositor the window has whatever size it
## is given, so the ride is drawn in a viewport of its own.
## Add `ENGINE="--gpu-index 0 --disable-vsync"`: a covered window can block on vsync.

const SETTLE := 3.0
const MEASURE := 20.0

var _what := ""
var _time := 0.0
var _frames := 0
var _cpu := 0.0
var _render_cpu := 0.0
var _render_gpu: Array[float] = []
var _rid: RID
var _stage: Stage
var _world_rid: RID
var _world_gpu: Array[float] = []
var _intervals: Array[float] = []
var _last := 0


func _init(_shell: Shell, what: String) -> void:
	_what = what


func _ready() -> void:
	var measured: Viewport = get_viewport()
	if _what.begins_with("ride"):
		for argument in OS.get_cmdline_user_args():
			if argument.begins_with("--quality="):
				ProjectSettings.set_setting("coach/world_quality", argument.trim_prefix("--quality="))
		_stage = Stage.new(Vector2i(1920, 1080))
		add_child(_stage)
		_stage.fixture.start_ride(_what == "ride-world")
		measured = _stage
	_rid = measured.get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(_rid, true)
	if _what == "ride-world":
		await _stage.frames(10)
		var world: WorldSlot = _stage.shell.world
		if not world.is_settled():
			await world.settled
		var view: Node = world.get_child(0)
		_world_rid = view.scene.get_viewport_rid()
		RenderingServer.viewport_set_measure_render_time(_world_rid, true)
		# What a frame costs, not how often one is asked for.
		OS.low_processor_usage_mode = false
	await get_tree().create_timer(SETTLE).timeout
	await _measure(_what)
	if _what == "ride-world":
		_stage.fixture.hold()
		_stage.fixture.show_snapshot(40, {"progress": "paused"})
		OS.low_processor_usage_mode = true
		await get_tree().create_timer(SETTLE).timeout
		await _measure("ride-world paused")
	get_tree().quit()


func _measure(name_: String) -> void:
	_render_cpu = 0.0
	_render_gpu.clear()
	_world_gpu.clear()
	_intervals.clear()
	_last = 0
	_frames = Engine.get_frames_drawn()
	_cpu = _cpu_seconds()
	_time = Time.get_ticks_usec() / 1e6
	var pieces := RideWidget.draws
	RenderingServer.frame_post_draw.connect(_on_frame)
	await get_tree().create_timer(MEASURE).timeout
	RenderingServer.frame_post_draw.disconnect(_on_frame)
	var seconds := Time.get_ticks_usec() / 1e6 - _time
	var drawn := Engine.get_frames_drawn() - _frames
	print("measure %s: window %s, %.1f s, %d frames drawn (%.2f per second), CPU %.1f %% of one core" % [
		name_, "1920x1080 viewport" if _what.begins_with("ride") else str(get_window().size), seconds, drawn,
		drawn / seconds, 100.0 * (_cpu_seconds() - _cpu) / seconds])
	if _what.begins_with("ride"):
		print("measure %s: the tiles' pieces drawn %.1f times per second" % [name_, (RideWidget.draws - pieces) / seconds])
	if not _render_gpu.is_empty():
		print("measure %s: per drawn frame, render CPU %.2f ms mean; interface GPU %s" % [
			name_, _render_cpu / _render_gpu.size(), _centiles(_render_gpu)])
	if _what == "ride-world" and not _intervals.is_empty():
		print("measure %s: frame time %s; world GPU %s" % [name_, _centiles(_intervals), _centiles(_world_gpu)])


func _centiles(values: Array[float]) -> String:
	if values.is_empty():
		return "none"
	values.sort()
	return "%.2f ms median, %.2f ms 95th centile" % [values[values.size() / 2], values[int(values.size() * 0.95)]]


func _on_frame() -> void:
	var now := Time.get_ticks_usec()
	if _last:
		_intervals.append((now - _last) / 1000.0)
	_last = now
	_render_cpu += RenderingServer.viewport_get_measured_render_time_cpu(_rid)
	_render_gpu.append(RenderingServer.viewport_get_measured_render_time_gpu(_rid))
	if _world_rid.is_valid():
		_world_gpu.append(RenderingServer.viewport_get_measured_render_time_gpu(_world_rid))


## User and system time of this process.
func _cpu_seconds() -> float:
	var fields := FileAccess.open("/proc/self/stat", FileAccess.READ).get_line().get_slice(") ", 1).split(" ")
	return (float(fields[11]) + float(fields[12])) / 100.0
