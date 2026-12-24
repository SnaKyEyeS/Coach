extends Node
## Builds one world and rides it. The speed comes from outside
## (UDP or a file) or from the command line.
##
## Options after `--`: --quality igpu (cheaper settings), --range FACTOR (draw
## distance of plants), --smaa, --log, --no-glow, --no-extras, --world NAME, --speed M_PER_S, --from METRES, --loop,
## --capture DIR, --shots 1234, --film DIR (frames of a ride from --from), --bench SECONDS, --report FILE, --udp PORT, --speed-file PATH,
## --scale FACTOR, --msaa 0|2|4, --density FACTOR, --no-shadows,
## --time NAME, --frames N, --no-cache
## Framing: --free x,y,w,h and --gap x,y,w,h (the band and the hole the app's
## tiles leave clear, in picture pixels), --hud (draw the tiles).
## --sheet DIR [--every 100] (one film frame every so many metres), --prepare
## (generate the geometry cache and quit; works headless), --route FILE,
## --clock MINUTES (where the ride's clock starts), --report-to PORT (events
## to the app; see README, "Contract with the app").

const RENDER_SIZE := Vector2i(1920, 1080)
const IGPU := {"msaa": "0", "smaa": "1", "scale": "0.75", "density": "0.6", "range": "0.8"}

var opts := {}
var route: Route
var land: Landscape
var world: World
var settings: Dictionary

var _viewport: SubViewport
var _root: Node3D
var _camera: Camera3D
var _rider: Rider
var _planting: Planting
var _udp: PacketPeerUDP
var _heard := 0  ## when the last UDP speed arrived, ms
var _s := 0.0
var _speed := 0.0
var _frame := RideCamera.new()
var _build_seconds := 0.0
var _minutes := 0.0  ## the ride's clock, for worlds whose light moves
var _sun: DirectionalLight3D
var _env: Environment
var _clock_due := 0.0
var _laps := 0
var _app_grade := NAN  ## the gradient the app says the trainer is set to
var _fade: ColorRect
var _events: PacketPeerUDP
var _event_due := 0.0


func _ready() -> void:
	_parse_args()
	_frame.free = RideCamera.rect(opts.get("free", ""), RideCamera.FREE)
	_frame.gap = RideCamera.rect(opts.get("gap", ""), RideCamera.GAP)
	_viewport = SubViewport.new()
	_viewport.size = RENDER_SIZE
	_viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(_viewport)
	var screen := TextureRect.new()
	screen.texture = _viewport.get_texture()
	screen.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	screen.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	screen.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(screen)
	_s = float(opts.from)
	_speed = float(opts.speed)
	_minutes = float(opts.get("clock", "0"))
	if opts.has("report-to"):
		_events = PacketPeerUDP.new()
		_events.set_dest_address("127.0.0.1", int(opts["report-to"]))
	await _build(opts.world)
	if opts.has("prepare"):
		get_tree().quit()
		return
	_overlay()
	_tell({"event": "ready", "world": opts.world, "length": route.length, "loop": route.loop,
		"build_s": _build_seconds})
	if opts.has("udp"):
		_udp = PacketPeerUDP.new()
		var err := _udp.bind(int(opts.udp), "127.0.0.1")
		if err != OK:
			push_error("cannot listen on UDP port %s: %s" % [opts.udp, error_string(err)])
	if opts.has("capture"):
		_capture()
	elif opts.has("bench"):
		_bench()
	elif opts.has("film"):
		_film()
	elif opts.has("sheet"):
		_sheet()


## Drawn over the picture, inside the viewport so that captures carry it: the
## seam's fade, and with --hud the app's tiles.
func _overlay() -> void:
	var layer := CanvasLayer.new()
	_viewport.add_child(layer)
	if opts.has("hud"):
		# Where the app's ride screen puts its tiles (1440x810 design units).
		for r: Rect2 in [Rect2(270, 16, 900, 102), Rect2(16, 492, 500, 170), Rect2(894, 492, 276, 170),
				Rect2(1182, 492, 242, 170), Rect2(16, 675, 1408, 120)]:
			var tile := ColorRect.new()
			tile.color = Color(0.13, 0.13, 0.13, 0.94)
			tile.position = r.position * 4.0 / 3.0
			tile.size = r.size * 4.0 / 3.0
			layer.add_child(tile)
		for r: Rect2 in [_frame.free, _frame.gap]:
			var edge := ReferenceRect.new()
			edge.editor_only = false
			edge.border_color = Color(1, 1, 0, 0.8)
			edge.border_width = 2.0
			edge.position = r.position
			edge.size = r.size
			layer.add_child(edge)
	_fade = ColorRect.new()
	_fade.color = Color(0, 0, 0, 0)
	_fade.size = Vector2(RENDER_SIZE)
	layer.add_child(_fade)


func _tell(event: Dictionary) -> void:
	if _events:
		_events.put_packet(JSON.stringify(event).to_utf8_buffer())


func _parse_args() -> void:
	opts = {"world": "holloway", "time": "", "speed": "0", "from": "0"}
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
	# Measured on the Iris Xe; explicit options still win.
	if opts.get("quality", "") == "igpu":
		opts.merge(IGPU)


## Loading progress, 0 to 1, for whoever shows the world.
signal progress_changed(value: float)

var _building := true
var _progress: ProgressBar


func _show_progress(value: float) -> void:
	progress_changed.emit(value)
	_progress.value = value * 100.0
	_tell({"event": "progress", "value": value})
	await get_tree().process_frame


func _build(name: String) -> void:
	_building = true
	var t0 := Time.get_ticks_msec()
	if not _progress:
		_progress = ProgressBar.new()
		_progress.set_anchors_preset(Control.PRESET_CENTER)
		_progress.custom_minimum_size = Vector2(400, 24)
		_progress.position = Vector2(440, 348)
		add_child(_progress)
	_progress.show()
	await _show_progress(0.0)
	_tell({"event": "progress", "value": 0.0})
	if _root:
		_root.free()
	DisplayServer.window_set_title("Coach world: " + name)
	var marks: Array = [["start", t0]]
	var mark := func(label: String) -> void: marks.append([label, Time.get_ticks_msec()])
	world = World.load_world(name)
	if not world:
		push_error("cannot load world " + name)
		_tell({"event": "error", "message": "cannot load world " + name})
		get_tree().quit(1)
		await get_tree().process_frame
		return
	world.route_override = opts.get("route", "")
	route = Route.load_file(world.route_path())
	var detail := float(opts.get("density", "1"))
	var cache_path := WorldCache.path(world, detail)
	var cache := {} if opts.has("no-cache") else WorldCache.read(cache_path)
	# A world with a land or terrain of its own computes them itself each time.
	var source: String = world.get_script().source_code
	var own_land := source.contains("func make_land") or source.contains("func make_terrain")
	Landscape.pending = {} if own_land else cache.get("land", {})
	land = world.make_land(route)
	mark.call("land")
	settings = world.settings(opts.time)
	_root = Node3D.new()
	_viewport.add_child(_root)
	_environment()
	var terrain := world.make_terrain(land)
	terrain.begin([] if own_land else cache.get("terrain", []))
	while not terrain.done():
		await _show_progress(0.05 + 0.25 * terrain.progress())
	terrain.finish(_root)
	mark.call("terrain")
	_planting = Planting.new(land, world)
	_planting.detail = detail
	_planting.reach = float(opts.get("range", "1"))
	var cells: Array = cache.get("cells", [])
	if cells.is_empty():
		await _plant()
		mark.call("scatter")
		cells = _planting.bake()
		if opts.has("prepare") and not opts.has("no-cache"):
			WorldCache.write(cache_path, world.id,
				{"land": land.snapshot(), "terrain": terrain.arrays(), "cells": cells})
		elif not opts.has("no-cache"):
			# Written behind the ride's back; a failure only costs the next load.
			WorkerThreadPool.add_task(WorldCache.write.bind(cache_path, world.id,
				{"land": land.snapshot(), "terrain": terrain.arrays(), "cells": cells}))
		mark.call("bake")
	if opts.has("prepare"):
		_tell({"event": "prepared", "world": name, "seconds": (Time.get_ticks_msec() - t0) / 1000.0})
		print("prepared %s in %.1f s: %s" % [name, (Time.get_ticks_msec() - t0) / 1000.0, cache_path])
		return
	_planting.spawn(_root, cells)
	mark.call("meshes")
	if not opts.has("no-extras"):
		world.extras(_root, _planting)
	mark.call("extras")
	_rider = Rider.new(world)
	_root.add_child(_rider)
	_camera = Camera3D.new()
	_camera.fov = settings.get("fov", 62.0)
	_camera.near = 0.15
	_camera.far = 14000.0
	_root.add_child(_camera)
	_viewport.msaa_3d = {"0": Viewport.MSAA_DISABLED, "2": Viewport.MSAA_2X, "4": Viewport.MSAA_4X}[opts.get("msaa", "2")]
	_viewport.screen_space_aa = Viewport.SCREEN_SPACE_AA_SMAA if opts.has("smaa") else Viewport.SCREEN_SPACE_AA_DISABLED
	var scale := float(opts.get("scale", "1"))
	_viewport.scaling_3d_scale = scale
	_viewport.scaling_3d_mode = Viewport.SCALING_3D_MODE_FSR if scale < 1.0 and RenderingServer.get_current_rendering_method() == "forward_plus" else Viewport.SCALING_3D_MODE_BILINEAR
	_place(0.0, true)
	_build_seconds = (Time.get_ticks_msec() - t0) / 1000.0
	var stages := ""
	for i in range(1, marks.size()):
		stages += " %s %.2f" % [marks[i][0], (marks[i][1] - marks[i - 1][1]) / 1000.0]
	print("stages:", stages, " (engine up at %.2f s)" % (t0 / 1000.0))
	_first_frame()
	_progress.hide()
	_building = false
	_clock_due = 0.0
	print("built %s in %.1f s, route %.0f m, %d instances" % [name, _build_seconds, route.length, _planting.instances])


## Azimuth as on a compass, north being -z.
func _to_sun() -> Vector3:
	var az := deg_to_rad(settings.sun.azimuth)
	var el := deg_to_rad(settings.sun.elevation)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


func _environment() -> void:
	var sun := DirectionalLight3D.new()
	_sun = sun
	sun.basis = Basis.looking_at(-_to_sun())
	sun.light_color = settings.sun.colour
	sun.shadow_enabled = settings.get("shadows", false) and not opts.has("no-shadows")
	sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	sun.directional_shadow_max_distance = 85.0
	_root.add_child(sun)

	var sky := Sky.new()
	sky.sky_material = world.sky_material()
	sky.radiance_size = Sky.RADIANCE_SIZE_32

	var e := Environment.new()
	_env = e
	e.background_mode = Environment.BG_SKY
	e.sky = sky
	e.reflected_light_source = Environment.REFLECTION_SOURCE_DISABLED
	var fog: Dictionary = settings.fog
	e.fog_enabled = true
	e.fog_mode = Environment.FOG_MODE_DEPTH
	e.fog_light_color = fog.colour
	e.fog_depth_begin = fog.begin
	e.fog_depth_end = fog.end
	e.fog_depth_curve = fog.curve
	e.fog_density = fog.max
	e.fog_sun_scatter = fog.scatter
	e.fog_sky_affect = 0.0
	# Linear, so that the screen shows the worlds' own colours.
	e.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	if settings.get("glow", 0.0) > 0.0 and not opts.has("no-glow"):
		e.glow_enabled = true
		e.glow_intensity = settings.glow
		e.glow_bloom = 0.05
		e.glow_blend_mode = Environment.GLOW_BLEND_MODE_SOFTLIGHT
		e.glow_hdr_threshold = 0.8
	var we := WorldEnvironment.new()
	we.environment = e
	_root.add_child(we)


func _read_speed() -> void:
	if _udp:
		while _udp.get_available_packet_count() > 0:
			if _take(_udp.get_packet().get_string_from_utf8()):
				_heard = Time.get_ticks_msec()
		# A silent sender has stopped or died: do not ride on for ever.
		if _heard > 0 and Time.get_ticks_msec() - _heard > 3000:
			_speed = 0.0
			_heard = 0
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
		if _number(v, "speed"):
			_speed = clampf(v.speed, 0.0, 30.0)
		_rider.cadence = clampf(v.cadence, 0.0, 200.0) if _number(v, "cadence") else -1.0
		_app_grade = clampf(v.grade, -0.3, 0.3) if _number(v, "grade") else NAN
		if _number(v, "distance"):
			_follow(float(v.distance))
		return true
	if not words[0].is_valid_float():
		return false
	_speed = clampf(words[0].to_float(), 0.0, 30.0)
	_rider.cadence = clampf(words[1].to_float(), 0.0, 200.0) if words.size() > 1 and words[1].is_valid_float() else -1.0
	return true


func _number(v: Dictionary, key: String) -> bool:
	return typeof(v.get(key)) == TYPE_FLOAT


## The app's distance rules: a small error is eased out, a large one jumped.
func _follow(distance: float) -> void:
	var s := fposmod(distance, route.length)
	var off := s - _s
	if absf(off) > route.length * 0.5:
		off -= signf(off) * route.length
	if absf(off) > 30.0:
		_s = s
		_place(0.0, true)
	else:
		_s = fposmod(_s + off * 0.1, route.length)


func _process(delta: float) -> void:
	if _building or opts.has("capture") or opts.has("film") or opts.has("sheet") or opts.has("prepare"):
		return
	_read_speed()
	var step := _speed * delta
	_s += step
	_minutes += delta / 60.0
	if _s >= route.length:
		var once := opts.has("speed") and not opts.has("loop") and not opts.has("udp") and not opts.has("bench")
		if once:
			get_tree().quit()
		if route.loop:
			# Round again: the same place, so nothing to snap.
			_s -= route.length
			_lap()
		else:
			# The route does not close: the jump back happens in the dark.
			_s = route.length
			if _fade.color.a >= 1.0:
				_s = 0.0
				_lap()
				_place(0.0, true)
	var seam := 1.0 if not route.loop and _s >= route.length - _speed * 1.0 and _speed > 0.0 else 0.0
	_fade.color.a = move_toward(_fade.color.a, seam, delta * 1.2)
	_move_clock(delta)
	_rider.advance(step, delta)
	_place(delta, false)
	_event_due -= delta
	if _event_due <= 0.0:
		_event_due = 0.5
		_tell({"event": "position", "distance": _s, "lap": _laps, "length": route.length, "grade": route.grade(_s)})
	if opts.has("log") and Engine.get_process_frames() % 60 == 0:
		print("at %.1f m, %.1f m/s" % [_s, _speed])


func _lap() -> void:
	_laps += 1
	_tell({"event": "lap", "lap": _laps})


## Moves a world's light along its keyed states, a few times a minute.
func _move_clock(delta: float) -> void:
	_clock_due -= delta
	var keys := world.clock_keys()
	if keys.is_empty() or _clock_due > 0.0:
		return
	_clock_due = 2.0
	var state := World.clock_state(keys, _minutes)
	if state.has("sun"):
		settings.sun.merge(state.sun, true)
		_sun.basis = Basis.looking_at(-_to_sun())
		_sun.light_color = settings.sun.colour
	if state.has("fog"):
		_env.fog_light_color = state.fog
	world.apply_clock(state)


## The world's scatter jobs, on the worker threads.
func _plant() -> void:
	var jobs := world.plant_jobs()
	var forks: Array[Planting] = []
	for k in jobs.size():
		forks.append(_planting.fork(k))
	var group := WorkerThreadPool.add_group_task(func(k: int) -> void: jobs[k].call(forks[k]), jobs.size())
	while not WorkerThreadPool.is_group_task_completed(group):
		await _show_progress(0.3 + 0.65 * WorkerThreadPool.get_group_processed_element_count(group) / jobs.size())
	WorkerThreadPool.wait_for_group_task_completion(group)
	for f in forks:
		_planting.merge(f)


## Puts the rider at `_s` and the camera behind him.
func _place(delta: float, snap: bool) -> void:
	var here := route.point(_s)
	var fw := route.forward(_s, 6.0)
	var slope := route.grade(_s)
	var right := fw.cross(Vector3.UP)
	var lateral := 0.45
	var at := here + right * lateral
	var tilt := (fw + Vector3.UP * slope).normalized()
	var bend := route.forward(_s + 6.0).dot(route.right(_s - 6.0)) / 12.0
	_rider.set_ride(slope if is_nan(_app_grade) else _app_grade, bend)
	var basis := Basis.looking_at(tilt, Vector3.UP) * Basis(Vector3.BACK, -_rider.roll)
	_rider.global_transform = Transform3D(basis, at + Vector3(0, 0.03, 0))
	_rider.cast_shadow_from(basis.inverse() * _to_sun())
	world.update(_s, land.canopy(_s))
	var vista := _vista(_s)
	_frame.place(route, _s, world.camera_rig(), _camera.fov, vista, land.open_side(_s) if vista > 0.0 else 0.0,
		world.camera, delta, snap)
	_camera.look_at_from_position(_frame.eye, _frame.target)


func _river(s: float) -> float:
	var v := 0.0
	for k in range(-2, 3):
		v += 1.0 if route.scenery(s + k * 25.0) == "stream" else 0.0
	return v / 5.0


func _vista(s: float) -> float:
	var v := 0.0
	for k in range(-2, 3):
		v += settings.get("vista", {}).get(route.scenery(s + k * 20.0), 0.0)
	return v / 5.0


func _first_frame() -> void:
	await RenderingServer.frame_post_draw
	print("first frame at %.2f s after engine start" % (Time.get_ticks_msec() / 1000.0))


func _frames(n: int) -> void:
	for i in n:
		await get_tree().process_frame


## Puts the rider at `_s` in the posture he would have there.
func _settle() -> void:
	_place(0.0, true)
	for i in 25:
		_rider.advance(0.6, 0.12)
	_place(0.0, true)


## One frame every --every metres, as the film camera sees it: the whole route
## at a glance, with the real framing.
func _sheet() -> void:
	var dir: String = opts.sheet
	DirAccess.make_dir_recursive_absolute(dir)
	if _speed <= 0.0:
		_speed = 8.0
	var every := maxf(float(opts.get("every", "100")), 10.0)
	var mark := every * 0.5
	while mark < route.length:
		# Ride the last three seconds up to the mark, so that every damped
		# movement is where a rider would find it.
		_s = maxf(mark - _speed * 3.0, 0.0)
		_settle()
		while _s < mark:
			_s += _speed / 30.0
			_rider.advance(_speed / 30.0, 1.0 / 30.0)
			_place(1.0 / 30.0, false)
		await _frames(8)
		await RenderingServer.frame_post_draw
		_viewport.get_texture().get_image().save_jpg("%s/at-%05d.jpg" % [dir, roundi(mark)], 0.9)
		mark += every
	get_tree().quit()


## Stills at the points named in the route file.
func _capture() -> void:
	var dir: String = opts.capture
	DirAccess.make_dir_recursive_absolute(dir)
	var only: String = opts.get("shots", "1234")
	for i in route.data.capture.size():
		if not only.contains(str(i + 1)):
			continue
		var shot: Dictionary = route.data.capture[i]
		_s = shot.at
		_settle()
		await _frames(12)
		await RenderingServer.frame_post_draw
		var img := _viewport.get_texture().get_image()
		var path := "%s/%s-%d.png" % [dir, opts.world, i + 1]
		img.save_png(path)
		print("saved ", path, " draws=", RenderingServer.viewport_get_render_info(_viewport.get_viewport_rid(),
			RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE, RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME),
			" tris=", RenderingServer.viewport_get_render_info(_viewport.get_viewport_rid(),
			RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE, RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME))
	get_tree().quit()


## A ride from --from at --speed as numbered frames, 30 to the second, to judge
## what only motion shows: popping, shimmer, repetition.
func _film() -> void:
	var dir: String = opts.film
	DirAccess.make_dir_recursive_absolute(dir)
	if _speed <= 0.0:
		_speed = 8.0
	await _frames(10)
	for i in int(opts.get("frames", "90")):
		_s += _speed / 30.0
		if route.loop:
			_s = fposmod(_s, route.length)
		_rider.advance(_speed / 30.0, 1.0 / 30.0)
		_place(1.0 / 30.0, false)
		await _frames(1)
		await RenderingServer.frame_post_draw
		_viewport.get_texture().get_image().save_jpg("%s/%04d.jpg" % [dir, i], 0.92)
	get_tree().quit()


## Rides stretches of the whole route with vsync off and records frame times.
func _bench() -> void:
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	var seconds := float(opts.bench)
	var rid := _viewport.get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(rid, true)
	if _speed <= 0.0:
		_speed = 8.0
	# Jump through the route in equal stretches so a short run covers all of it.
	var stretches := 8
	var times := PackedFloat32Array()
	var gpu := 0.0
	var cpu := 0.0
	var draws := 0
	var tris := 0
	await _frames(60)
	for k in stretches:
		_s = route.length * (k + 0.25) / stretches
		_place(0.0, true)
		await _frames(20)
		var start := Time.get_ticks_usec()
		var last := start
		while Time.get_ticks_usec() - start < seconds / stretches * 1e6:
			await get_tree().process_frame
			var now := Time.get_ticks_usec()
			times.append((now - last) / 1000.0)
			last = now
			gpu += RenderingServer.viewport_get_measured_render_time_gpu(rid)
			cpu += RenderingServer.viewport_get_measured_render_time_cpu(rid) + RenderingServer.get_frame_setup_time_cpu()
			draws = maxi(draws, RenderingServer.viewport_get_render_info(rid, RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE, RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME))
			tris = maxi(tris, RenderingServer.viewport_get_render_info(rid, RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE, RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME))
	var n := times.size()
	var sum := 0.0
	for t in times:
		sum += t
	times.sort()
	var result := {
		"world": opts.world, "method": RenderingServer.get_current_rendering_method(),
		"gpu": RenderingServer.get_video_adapter_name(), "frames": n,
		"fps": 1000.0 * n / sum, "ms_mean": sum / n, "ms_p50": times[n / 2], "ms_p95": times[n * 95 / 100],
		"ms_p99": times[n * 99 / 100], "gpu_ms": gpu / n, "cpu_render_ms": cpu / n,
		"max_draws": draws, "max_tris": tris,
		"video_mem_mb": RenderingServer.get_rendering_info(RenderingServer.RENDERING_INFO_VIDEO_MEM_USED) / 1048576.0,
		"static_mem_mb": OS.get_static_memory_usage() / 1048576.0,
		"build_s": _build_seconds, "instances": _planting.instances,
		"args": " ".join(OS.get_cmdline_user_args())}
	var line := JSON.stringify(result)
	print("BENCH ", line)
	if opts.has("report"):
		var f := FileAccess.open(opts.report, FileAccess.READ_WRITE if FileAccess.file_exists(opts.report) else FileAccess.WRITE)
		f.seek_end()
		f.store_line(line)
	get_tree().quit()


func _unhandled_key_input(event: InputEvent) -> void:
	if not event.is_pressed():
		return
	var key := (event as InputEventKey).keycode
	if _building and key != KEY_ESCAPE:
		return
	var ids := World.ids()
	if key >= KEY_1 and key < KEY_1 + ids.size():
		opts.world = ids[key - KEY_1]
		_build(opts.world)
	elif key == KEY_UP:
		_speed += 1.0
	elif key == KEY_DOWN:
		_speed = maxf(_speed - 1.0, 0.0)
	elif key == KEY_ESCAPE:
		get_tree().quit()
