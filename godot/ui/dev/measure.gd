extends Node
## Measures what the running interface costs, then quits:
##   ./run.sh --core=fixture --measure=idle         the window with the home screen at rest
##   ./run.sh --core=fixture --measure=ride         a replayed ride, drawn at 1920 by 1080
##   ./run.sh --core=fixture --measure=ride-world   the same over a picture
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


func _init(_shell: Shell, what: String) -> void:
	_what = what


func _ready() -> void:
	var measured: Viewport = get_viewport()
	if _what.begins_with("ride"):
		var stage := Stage.new(Vector2i(1920, 1080))
		add_child(stage)
		stage.fixture.start_ride(_what == "ride-world")
		measured = stage
	_rid = measured.get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(_rid, true)
	await get_tree().create_timer(SETTLE).timeout
	_frames = Engine.get_frames_drawn()
	_cpu = _cpu_seconds()
	_time = Time.get_ticks_usec() / 1e6
	RenderingServer.frame_post_draw.connect(_on_frame)
	await get_tree().create_timer(MEASURE).timeout
	var seconds := Time.get_ticks_usec() / 1e6 - _time
	var drawn := Engine.get_frames_drawn() - _frames
	print("measure %s: window %s, %.1f s, %d frames drawn (%.2f per second), CPU %.1f %% of one core" % [
		_what, "1920x1080 viewport" if _what.begins_with("ride") else str(get_window().size), seconds, drawn, drawn / seconds, 100.0 * (_cpu_seconds() - _cpu) / seconds])
	if not _render_gpu.is_empty():
		_render_gpu.sort()
		print("measure %s: per drawn frame, render CPU %.2f ms mean; GPU %.2f ms median, %.2f ms 95th centile" % [
			_what, _render_cpu / _render_gpu.size(), _render_gpu[_render_gpu.size() / 2],
			_render_gpu[int(_render_gpu.size() * 0.95)]])
	get_tree().quit()


func _on_frame() -> void:
	_render_cpu += RenderingServer.viewport_get_measured_render_time_cpu(_rid)
	_render_gpu.append(RenderingServer.viewport_get_measured_render_time_gpu(_rid))


## User and system time of this process.
func _cpu_seconds() -> float:
	var fields := FileAccess.open("/proc/self/stat", FileAccess.READ).get_line().get_slice(") ", 1).split(" ")
	return (float(fields[11]) + float(fields[12])) / 100.0
