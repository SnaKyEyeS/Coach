extends Node
## The stand-alone harness around WorldView: rides it from the command line,
## from UDP or from a file, and takes the captures and measurements.
##
## Options after `--`: --world NAME, --route FILE, --quality low, --speed
## M_PER_S, --from METRES, --loop, --log, --udp PORT, --report-to PORT (events
## to the sender; see README), --speed-file PATH, --free x,y,w,h, --gap x,y,w,h,
## --hud (draw the tiles), --clock MINUTES, --clock-rate MINUTES_PER_SECOND,
## --capture DIR [--shots 1234], --film DIR [--frames N], --sheet DIR
## [--every 100], --bench SECONDS [--worst FILE] [--lap] [--report FILE],
## --first-frame [--watch SECONDS] (quit once a frame is up, to time a start; or
## ride on and print the longest frame), --stats, --prepare
## (fill the geometry cache and quit; works headless).
## Cost knobs: --range, --density, --scale, --msaa 0|2|4, --smaa, --no-glow,
## --no-shadows, --no-extras, --no-fades, --no-batch, --no-cache, --time NAME.

const VIEW := preload("../world_view.tscn")

## What --bench holds a world to, on the Intel GPU at 1920x1080 with the
## interface still to be drawn on top.
const BUDGET := {"ms_p95": 12.0, "max_draws": 1200, "max_tris": 3000000, "instances": 300000}

var opts := {}
var view: WorldView

var _udp: PacketPeerUDP
var _events: PacketPeerUDP
var _event_due := 0.0
var _first_frame := 0.0
var _speed := 0.0
var _progress: ProgressBar


func _ready() -> void:
	_parse_args()
	view = VIEW.instantiate()
	view.options = opts
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	view.cache_only = opts.has("prepare")
	view.manual = opts.has("capture") or opts.has("film") or opts.has("sheet") or opts.has("bench")
	# Captures and figures are of the full picture, whatever the window.
	view.render_size = RideCamera.rect("0,0," + str(opts.get("size", "1920,1080")), Rect2(0, 0, 1920, 1080)).size
	add_child(view)
	if opts.has("report-to"):
		_events = PacketPeerUDP.new()
		_events.set_dest_address("127.0.0.1", int(opts["report-to"]))
	_progress = ProgressBar.new()
	_progress.set_anchors_preset(Control.PRESET_CENTER)
	_progress.custom_minimum_size = Vector2(400, 24)
	_progress.position = Vector2(440, 348)
	add_child(_progress)
	view.progress.connect(_on_progress)
	view.lap.connect(func(n: int) -> void: _tell({"event": "lap", "lap": n}))
	view.error.connect(_on_error)
	await _load(opts.world)


func _load(id: String) -> void:
	DisplayServer.window_set_title("Coach world: " + id)
	_progress.show()
	if opts.has("free"):
		view.set_free_rect(_local(RideCamera.rect(opts.free, RideCamera.FREE)))
	if opts.has("gap"):
		view.set_gap(_local(RideCamera.rect(opts.gap, RideCamera.GAP)))
	view.set_clock(float(opts.get("clock", "0")))
	await view.prepare(id, opts.get("route", ""), opts.get("quality", "medium"), float(opts.get("from", "0")))
	_progress.hide()
	if not view.route:
		return
	if opts.has("prepare"):
		_tell({"event": "prepared", "world": id, "seconds": view.build_seconds})
		print("prepared %s in %.1f s: %s" % [id, view.build_seconds, view.cache_path])
		get_tree().quit()
		return
	await RenderingServer.frame_post_draw
	_first_frame = Time.get_ticks_msec() / 1000.0
	print("first frame at %.2f s after engine start" % _first_frame)
	print("built %s in %.1f s, route %.0f m, %d instances" % [id, view.build_seconds, view.route_length, view.planting.instances])
	_tell({"event": "ready", "world": id, "length": view.route_length, "loop": view.route.loop,
		"build_s": view.build_seconds})
	if opts.has("first-frame"):
		if opts.has("watch"):
			await _watch(float(opts.watch))
		_end()
		return
	if opts.has("hud"):
		_hud()
	view.silence_timeout = 3.0 if opts.has("udp") else 0.0
	_speed = float(opts.speed)
	view.set_motion(_speed)
	if opts.has("udp") and not _udp:
		_udp = PacketPeerUDP.new()
		var err := _udp.bind(int(opts.udp), "127.0.0.1")
		if err != OK:
			push_error("cannot listen on UDP port %s: %s" % [opts.udp, error_string(err)])
	if opts.has("stats"):
		print("stages ms ", view.stages)
		_stats()
		await _bill()
		_end()
		return
	if opts.has("capture"):
		_capture()
	elif opts.has("bench"):
		_bench()
	elif opts.has("film"):
		_film()
	elif opts.has("sheet"):
		_sheet()


## A rectangle given in picture pixels, in the view's own units.
func _local(r: Rect2) -> Rect2:
	var k := (view.size.y if view.size.y >= 1.0 else 1080.0) / 1080.0
	return Rect2(r.position * k, r.size * k)


func _parse_args() -> void:
	opts = {"world": "holloway", "speed": "0"}
	var args := OS.get_cmdline_user_args()
	var i := 0
	while i < args.size():
		var key := args[i].trim_prefix("--")
		if i + 1 < args.size() and not args[i + 1].begins_with("--"):
			opts[key] = args[i + 1]
			i += 2
		else:
			opts[key] = "1"
			i += 1


func _on_progress(value: float) -> void:
	_progress.value = value * 100.0
	_tell({"event": "progress", "value": value})
	if opts.has("prepare"):
		print("progress %.2f" % value)


func _on_error(message: String) -> void:
	_tell({"event": "error", "message": message})
	get_tree().quit(1)


func _tell(event: Dictionary) -> void:
	if _events:
		_events.put_packet(JSON.stringify(event).to_utf8_buffer())


## With --hud: where the app's ride screen puts its tiles (1440x810 design
## units), and the two rectangles the camera keeps to.
func _hud() -> void:
	var layer := CanvasLayer.new()
	view.scene.add_child(layer)
	for r: Rect2 in [Rect2(270, 16, 900, 102), Rect2(16, 492, 500, 170), Rect2(894, 492, 276, 170),
			Rect2(1182, 492, 242, 170), Rect2(16, 675, 1408, 120)]:
		var tile := ColorRect.new()
		tile.color = Color(0.13, 0.13, 0.13, 0.94)
		tile.position = r.position * 4.0 / 3.0
		tile.size = r.size * 4.0 / 3.0
		layer.add_child(tile)
	view.settle(view.ride_position)
	for r: Rect2 in view.frame_rects():
		var edge := ReferenceRect.new()
		edge.editor_only = false
		edge.border_color = Color(1, 1, 0, 0.8)
		edge.border_width = 2.0
		edge.position = r.position
		edge.size = r.size
		layer.add_child(edge)


func _read_speed() -> void:
	if _udp:
		while _udp.get_available_packet_count() > 0:
			_take(_udp.get_packet().get_string_from_utf8())
	if opts.has("speed-file") and Engine.get_process_frames() % 10 == 0:
		_take(FileAccess.get_file_as_string(opts["speed-file"]))


## One reading from outside: "speed [cadence]" (m/s, rev/min), or a JSON object
## with any of speed, cadence, grade (rise over run), distance (m along the
## route, ridden from its start, laps included).
func _take(text: String) -> bool:
	var words := text.strip_edges().split(" ", false)
	if words.is_empty():
		return false
	if words[0].begins_with("{"):
		var v: Variant = JSON.parse_string(text)
		if not v is Dictionary:
			return false
		if typeof(v.get("speed")) == TYPE_FLOAT:
			_speed = v.speed
		view.set_motion(_speed, _number(v, "cadence", -1.0), _number(v, "grade", NAN), _number(v, "distance", NAN))
		return true
	if not words[0].is_valid_float():
		return false
	_speed = words[0].to_float()
	view.set_motion(_speed, words[1].to_float() if words.size() > 1 and words[1].is_valid_float() else -1.0)
	return true


func _number(v: Dictionary, key: String, fallback: float) -> float:
	return v[key] if typeof(v.get(key)) == TYPE_FLOAT else fallback


func _process(delta: float) -> void:
	if not view or view.state != WorldView.State.RIDING or view.manual:
		return
	_read_speed()
	if opts.has("clock-rate"):
		view.set_clock(float(opts.get("clock", "0")) + Time.get_ticks_msec() / 1000.0 * float(opts["clock-rate"]))
	var once := opts.has("speed") and not opts.has("loop") and not opts.has("udp")
	if once and (view.lap_count > 0 or view.ride_position >= view.route_length):
		get_tree().quit()
	_event_due -= delta
	if _event_due <= 0.0:
		_event_due = 0.5
		_tell({"event": "position", "distance": view.ride_position, "lap": view.lap_count,
			"length": view.route_length, "grade": view.route.grade(view.ride_position)})
	if opts.has("log") and Engine.get_process_frames() % 60 == 0:
		print("at %.1f m, %.1f m/s" % [view.ride_position, _speed])


func _frames(n: int) -> void:
	for i in n:
		await get_tree().process_frame


func _image() -> Image:
	await RenderingServer.frame_post_draw
	return view.scene.get_texture().get_image()


func _info(what: RenderingServer.ViewportRenderInfo) -> int:
	return RenderingServer.viewport_get_render_info(view.scene.get_viewport_rid(),
		RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE, what)


## One frame every --every metres, as the film camera sees it: the whole route
## at a glance, with the real framing.
func _sheet() -> void:
	var dir: String = opts.sheet
	DirAccess.make_dir_recursive_absolute(dir)
	var speed := _speed if _speed > 0.0 else 8.0
	var every := maxf(float(opts.get("every", "100")), 10.0)
	var mark := every * 0.5
	while mark < view.route_length:
		# Ride the last three seconds up to the mark, so that every damped
		# movement is where a rider would find it.
		var s := maxf(mark - speed * 3.0, 0.0)
		view.settle(s)
		while s < mark:
			s += speed / 30.0
			view.jump(s)
			view.advance(speed / 30.0, 1.0 / 30.0)
		await _frames(8)
		(await _image()).save_jpg("%s/at-%05d.jpg" % [dir, roundi(mark)], 0.9)
		mark += every
	_end()


## Ends a harness run. Godot 4.7.2 on Wayland can hang for good while it quits:
## ~DisplayServerWayland joins its event thread, which sleeps in poll() on a
## compositor with nothing more to say (seen off-screen, two runs in four). All
## is written by then, so a watcher ends a process that lingers.
func _end(code := 0) -> void:
	if OS.get_name() == "Linux" and DisplayServer.get_name() == "Wayland":
		var pid := OS.get_process_id()
		OS.create_process("sh", ["-c", ("exec >/dev/null 2>&1 </dev/null; sleep 6; "
			+ "grep -qa godot /proc/%d/cmdline && kill -9 %d") % [pid, pid]])
	get_tree().quit(code)


## Stills at the points named in the route file.
func _capture() -> void:
	var dir: String = opts.capture
	DirAccess.make_dir_recursive_absolute(dir)
	var only: String = opts.get("shots", "1234")
	for i in view.route.data.capture.size():
		if not only.contains(str(i + 1)):
			continue
		view.settle(view.route.data.capture[i].at)
		await _frames(12)
		var path := "%s/%s-%d.png" % [dir, view.world.id, i + 1]
		(await _image()).save_png(path)
		print("saved ", path, " draws=", _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME),
			" tris=", _info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME))
	_end()


## A ride from --from at --speed as numbered frames, 30 to the second, to judge
## what only motion shows: popping, shimmer, repetition.
func _film() -> void:
	var dir: String = opts.film
	DirAccess.make_dir_recursive_absolute(dir)
	var speed := _speed if _speed > 0.0 else 8.0
	var cadence := float(opts.get("cadence", "-1"))
	view.set_motion(speed, cadence)
	view.settle(float(opts.get("from", "0")))
	await _frames(10)
	for i in int(opts.get("frames", "90")):
		if opts.has("clock-rate"):
			view.set_clock(float(opts.get("clock", "0")) + i / 30.0 * float(opts["clock-rate"]))
		view.ride(1.0 / 30.0)
		await _frames(1)
		(await _image()).save_jpg("%s/%04d.jpg" % [dir, i], 0.92)
	_end()


## What each kind of plant costs: cells are draw calls at most, per surface.
func _stats() -> void:
	var table := view.planting.table()
	var names := table.keys()
	names.sort_custom(func(a: String, b: String) -> bool: return table[a].tris > table[b].tris)
	print("%-18s %7s %9s %5s %7s %9s" % ["kind", "cells", "instances", "surf", "verts", "Mtris all"])
	for n: String in names:
		var e: Dictionary = table[n]
		print("%-18s %7d %9d %5d %7d %9.1f" % [n, e.cells, e.instances, e.surfaces, e.verts, e.tris / 1e6])


## Draw calls and triangles by owner, over eight places on the route: what
## each kind of plant costs where the rider actually is.
func _bill() -> void:
	view.manual = true
	var nodes: Array[Node] = view.scene.find_children("*", "GeometryInstance3D", true, false)
	var groups := {}
	for n: Node in nodes:
		var owner_name: String = n.get_meta("kind", "(other)")
		if view.rider.is_ancestor_of(n):
			owner_name = "(rider)"
		if not groups.has(owner_name):
			groups[owner_name] = []
		groups[owner_name].append(n)
	var draws := {}
	var tris := {}
	var gpu := {}
	var total := Vector2.ZERO
	var rid := view.scene.get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(rid, true)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	for k in 8:
		view.settle(view.route_length * (k + 0.25) / 8)
		await _frames(4)
		var all := Vector2(_info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME),
			_info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME))
		total += all / 8.0
		for g: String in groups:
			var hidden: Array[Node] = []
			for n: Node3D in groups[g]:
				if n.visible:
					n.visible = false
					hidden.append(n)
			await _frames(3)
			# Shown, hidden, shown, hidden: a busy machine moves both alike.
			var without: Array[float] = []
			var with_it: Array[float] = []
			for round in 2:
				for n: Node3D in hidden:
					n.visible = true
				await _frames(4)
				with_it.append(await _median_gpu())
				for n: Node3D in hidden:
					n.visible = false
				await _frames(4)
				without.append(await _median_gpu())
			gpu[g] = gpu.get(g, 0.0) + (with_it[0] + with_it[1] - without[0] - without[1]) / 16.0
			draws[g] = draws.get(g, 0.0) + (all.x - _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME)) / 8.0
			tris[g] = tris.get(g, 0.0) + (all.y - _info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME)) / 8.0
			for n: Node3D in hidden:
				n.visible = true
	var names := draws.keys()
	names.sort_custom(func(a: String, b: String) -> bool: return draws[a] > draws[b])
	print("mean per frame: %d draws, %.2f Mtris" % [total.x, total.y / 1e6])
	print("%-20s %6s %8s %7s" % ["owner", "draws", "Mtris", "GPU ms"])
	for g: String in names:
		if draws[g] >= 1.0 or tris[g] >= 2e4 or gpu[g] >= 0.3:
			print("%-20s %6d %8.2f %7.2f" % [g, draws[g], tris[g] / 1e6, gpu[g]])


func _median_gpu() -> float:
	var seen: Array[float] = []
	for i in 5:
		await _frames(1)
		seen.append(_gpu_ms())
	seen.sort()
	return seen[2]


## Rides on for `seconds` from the first frame and says the longest one: what
## is left of the building after the world said it was ready.
func _watch(seconds: float) -> void:
	view.set_motion(_speed if _speed > 0.0 else 8.0)
	view.silence_timeout = 0.0
	var start := Time.get_ticks_usec()
	var last := start
	var longest := 0
	while last - start < seconds * 1e6:
		await get_tree().process_frame
		var now := Time.get_ticks_usec()
		longest = maxi(longest, now - last)
		last = now
	print("longest frame %.0f ms" % (longest / 1000.0))


## Frame times with vsync off, held to the budget; exit code 1 if the world is
## over it. Over eight equal stretches of the route, so that a short run covers
## all of it; or held at --from METRES, or at the worst place of the lap with
## --worst FILE (found once, kept in FILE); --lap adds the whole lap, ridden
## once in SECONDS. One BENCH line a pass.
func _bench() -> void:
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	var seconds := float(opts.bench)
	RenderingServer.viewport_set_measure_render_time(view.scene.get_viewport_rid(), true)
	view.set_motion(_speed if _speed > 0.0 else 8.0)
	view.silence_timeout = 0.0
	await _frames(60)
	var held := float(opts.get("from", "-1"))
	var mode := "held" if held >= 0.0 else "stretches"
	if opts.has("worst"):
		held = await _worst(opts.worst)
		mode = "worst"
	var within := _report(await _ride_stretches(seconds, held), mode, held)
	if opts.has("lap"):
		within = _report(await _ride_lap(seconds), "lap", -1.0) and within
	_end(0 if within else 1)


func _ride_stretches(seconds: float, held: float) -> Dictionary:
	var stretches := 8
	var samples := _samples()
	for k in stretches:
		view.settle(held if held >= 0.0 else view.route_length * (k + 0.25) / stretches)
		view.manual = false
		await _frames(20)
		var start := Time.get_ticks_usec()
		var last := start
		while Time.get_ticks_usec() - start < seconds / stretches * 1e6:
			await get_tree().process_frame
			var now := Time.get_ticks_usec()
			_sample(samples, (now - last) / 1000.0)
			last = now
		view.manual = true
	return samples


## The whole lap once, however long it is, in `seconds`: the rider and camera
## are put where they would be at each frame.
func _ride_lap(seconds: float) -> Dictionary:
	var samples := _samples()
	view.manual = true
	view.settle(0.0)
	await _frames(20)
	var start := Time.get_ticks_usec()
	var last := start
	while last - start < seconds * 1e6:
		view.glide(view.route_length * minf((last - start) / (seconds * 1e6), 0.999), 1.0 / 60.0)
		await get_tree().process_frame
		var now := Time.get_ticks_usec()
		_sample(samples, (now - last) / 1000.0)
		last = now
	return samples


func _samples() -> Dictionary:
	return {"times": PackedFloat32Array(), "gpu": 0.0, "cpu": 0.0, "draws": 0, "tris": 0}


func _sample(into: Dictionary, ms: float) -> void:
	into.times.append(ms)
	into.gpu += _gpu_ms()
	into.cpu += _cpu_ms()
	into.draws = maxi(into.draws, _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME))
	into.tris = maxi(into.tris, _info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME))


func _gpu_ms() -> float:
	return RenderingServer.viewport_get_measured_render_time_gpu(view.scene.get_viewport_rid())


func _cpu_ms() -> float:
	return RenderingServer.viewport_get_measured_render_time_cpu(view.scene.get_viewport_rid()) \
		+ RenderingServer.get_frame_setup_time_cpu()


## Where on the lap a frame costs most (GPU and render CPU time), looking every
## 100 m, or 160 places if that is fewer. Kept in `file` for this world as it is
## built now (the geometry cache's name carries its sources).
func _worst(file: String) -> float:
	var key: String = view.cache_path.get_file()
	var known: Variant = JSON.parse_string(FileAccess.get_file_as_string(file)) if FileAccess.file_exists(file) else null
	if not known is Dictionary:
		known = {}
	if known.has(key):
		return known[key]
	view.manual = true
	var places := clampi(ceili(view.route_length / 100.0), 1, 160)
	var worst := 0.0
	var most := 0.0
	for i in places:
		var s := view.route_length * i / places
		view.settle(s)
		await _frames(6)
		var costs: Array[float] = []
		for f in 5:
			await _frames(1)
			costs.append(_gpu_ms() + _cpu_ms())
		costs.sort()
		if costs[2] > most:
			most = costs[2]
			worst = s
	known[key] = roundf(worst)
	FileAccess.open(file, FileAccess.WRITE).store_string(JSON.stringify(known, "\t"))
	print("worst place %.0f m (%.1f ms)" % [worst, most])
	return known[key]


## Prints one pass; true if within the budget.
func _report(samples: Dictionary, mode: String, at: float) -> bool:
	var times: PackedFloat32Array = samples.times
	var n := times.size()
	var sum := 0.0
	for t in times:
		sum += t
	times.sort()
	var result := {
		"world": view.world.id, "mode": mode, "at_m": roundf(at), "method": RenderingServer.get_current_rendering_method(),
		"gpu": RenderingServer.get_video_adapter_name(), "frames": n,
		"fps": 1000.0 * n / sum, "ms_mean": sum / n, "ms_p50": times[n / 2], "ms_p95": times[n * 95 / 100],
		"ms_p99": times[n * 99 / 100], "gpu_ms": samples.gpu / n, "cpu_render_ms": samples.cpu / n,
		"max_draws": samples.draws, "max_tris": samples.tris,
		"video_mem_mb": RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_VIDEO_MEM_USED) / 1048576.0,
		"static_mem_mb": OS.get_static_memory_usage() / 1048576.0,
		"build_s": view.build_seconds, "first_frame_s": _first_frame, "instances": view.planting.instances,
		"args": " ".join(OS.get_cmdline_user_args())}
	var line := JSON.stringify(result)
	print("BENCH ", line)
	if opts.has("report"):
		var f := FileAccess.open(opts.report, FileAccess.READ_WRITE if FileAccess.file_exists(opts.report) else FileAccess.WRITE)
		f.seek_end()
		f.store_line(line)
	var over := PackedStringArray()
	for key: String in BUDGET:
		if result[key] > BUDGET[key]:
			over.append("%s %s > %s" % [key, str(snappedf(result[key], 0.1)), str(BUDGET[key])])
	if over.is_empty():
		print("BUDGET %s (%s): within" % [view.world.id, mode])
	else:
		printerr("BUDGET %s (%s): OVER  %s" % [view.world.id, mode, ", ".join(over)])
	return over.is_empty()


func _unhandled_key_input(event: InputEvent) -> void:
	if not event.is_pressed():
		return
	var key := (event as InputEventKey).keycode
	if key == KEY_ESCAPE:
		get_tree().quit()
		return
	if view.state != WorldView.State.RIDING:
		return
	var ids := World.ids()
	if key >= KEY_1 and key < KEY_1 + ids.size():
		_load(ids[key - KEY_1])
	elif key == KEY_UP:
		_speed += 1.0
		view.set_motion(_speed)
	elif key == KEY_DOWN:
		_speed = maxf(_speed - 1.0, 0.0)
		view.set_motion(_speed)
