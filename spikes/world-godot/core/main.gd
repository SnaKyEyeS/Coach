extends Node
## Builds one world and rides it. The speed comes from outside
## (UDP or a file) or from the command line.
##
## Options after `--`: --quality igpu (cheaper settings), --range FACTOR (draw
## distance of plants), --smaa, --log, --no-glow, --no-extras, --world NAME, --speed M_PER_S, --from METRES, --loop,
## --capture DIR, --shots 1234, --film DIR (frames of a ride from --from), --bench SECONDS, --report FILE, --udp PORT, --speed-file PATH,
## --scale FACTOR, --msaa 0|2|4, --density FACTOR, --no-shadows,
## --time NAME, --frames N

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
var _cam_pos := Vector3.ZERO
var _cam_target := Vector3.ZERO
var _build_seconds := 0.0


func _ready() -> void:
	_parse_args()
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
	_build(opts.world)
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


func _build(name: String) -> void:
	var t0 := Time.get_ticks_msec()
	if _root:
		_root.free()
	DisplayServer.window_set_title("Coach world: " + name)
	world = World.load_world(name)
	route = Route.load_file(world.route_path())
	land = Landscape.new(route, world.land_rules())
	settings = world.settings(opts.time)
	_root = Node3D.new()
	_viewport.add_child(_root)
	_environment()
	Terrain.new(land, world).build(_root)
	_planting = Planting.new(land, world)
	_planting.detail = float(opts.get("density", "1"))
	_planting.reach = float(opts.get("range", "1"))
	world.plant(_planting)
	_planting.flush(_root)
	if not opts.has("no-extras"):
		world.extras(_root, _planting)
	_rider = Rider.new(world)
	_root.add_child(_rider)
	_camera = Camera3D.new()
	_camera.fov = 62.0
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
	print("built %s in %.1f s, route %.0f m, %d instances" % [name, _build_seconds, route.length, _planting.instances])


## Azimuth as on a compass, north being -z.
func _to_sun() -> Vector3:
	var az := deg_to_rad(settings.sun.azimuth)
	var el := deg_to_rad(settings.sun.elevation)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


func _environment() -> void:
	var sun := DirectionalLight3D.new()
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
			var text := _udp.get_packet().get_string_from_utf8().strip_edges()
			if text.is_valid_float():
				_speed = clampf(text.to_float(), 0.0, 30.0)
				_heard = Time.get_ticks_msec()
		# A silent sender has stopped or died: do not ride on for ever.
		if _heard > 0 and Time.get_ticks_msec() - _heard > 3000:
			_speed = 0.0
			_heard = 0
	if opts.has("speed-file") and Engine.get_process_frames() % 10 == 0:
		var text := FileAccess.get_file_as_string(opts["speed-file"]).strip_edges()
		if text.is_valid_float():
			_speed = clampf(text.to_float(), 0.0, 30.0)


func _process(delta: float) -> void:
	if opts.has("capture") or opts.has("film"):
		return
	_read_speed()
	var step := _speed * delta
	_s += step
	if _s > route.length:
		if opts.has("speed") and not opts.has("loop") and not opts.has("udp") and not opts.has("bench"):
			get_tree().quit()
		_s = 0.0
		_place(0.0, true)
	_rider.advance(step, delta)
	_place(delta, false)
	if opts.has("log") and Engine.get_process_frames() % 60 == 0:
		print("at %.1f m, %.1f m/s" % [_s, _speed])


## Puts the rider at `_s` and the camera behind him.
func _place(delta: float, snap: bool) -> void:
	var here := route.point(_s)
	var fw := route.forward(_s, 6.0)
	var slope := route.grade(_s)
	var right := fw.cross(Vector3.UP)
	var lateral := 0.45
	var at := here + right * lateral
	var tilt := (fw + Vector3.UP * slope).normalized()
	_rider.global_transform = Transform3D(Basis.looking_at(tilt, Vector3.UP), at + Vector3(0, 0.03, 0))
	var back := route.point(maxf(_s - 4.3, 0.0))
	if _s < 4.3:
		back = here - fw * (4.3 - _s)
	world.update(_s, land.canopy(_s))
	var pos := back + route.right(_s - 4.3) * lateral * 0.3 + Vector3(0, 2.05, 0)
	var target := route.point(_s + 9.0) + right * lateral * 0.5 + Vector3(0, 1.05, 0)
	# Keep the eye nearly level so that gradients show: the road rises in the
	# frame on a climb and drops away on a descent.
	target.y = lerpf(target.y, here.y + 1.05, 0.55)
	# Where the land falls away, lift the eye and turn it to the view.
	var vista := _vista(_s)
	pos.y += vista * 0.55
	if vista > 0.0:
		var side := land.open_side(_s)
		target += right * side * vista * 2.2
		target.y += vista * 0.25
	var k := 1.0 if snap else 1.0 - exp(-delta * 6.0)
	_cam_pos = _cam_pos.lerp(pos, k)
	_cam_target = _cam_target.lerp(target, k)
	_camera.look_at_from_position(_cam_pos, _cam_target)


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


func _frames(n: int) -> void:
	for i in n:
		await get_tree().process_frame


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
		_rider.advance(0.6, 0.12)
		_place(0.0, true)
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
