extends SceneTree
## Where a leaf world's GPU time goes.
##
##   godot --path . --rendering-method mobile --gpu-index 0 --disable-vsync
##       -s kits/leafpaint/profile.gd -- --world holloway [--scan 50] [--at 1234,5678]
##       [--only a,b] [--blocks 6] [--options no-glow=1]
##
## --scan: a figure every N metres of the lap, then the worst places.
## --at: at each place, every layer switched off in turn, measured with and
## without alternately (A/B/A/B) so that a busy machine moves both alike.
## GPU times are medians of the frames of a block.

var opts := {"world": "holloway", "blocks": "6"}
var view: WorldView
var rid: RID


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	for i in range(0, args.size() - 1, 2):
		opts[args[i].trim_prefix("--")] = args[i + 1]
	_run()


func _run() -> void:
	await process_frame
	view = load(World.root().path_join("world_view.tscn")).instantiate()
	for pair: String in str(opts.get("options", "")).split(",", false):
		view.options[pair.get_slice("=", 0)] = pair.get_slice("=", 1)
	view.render_size = Vector2i(1920, 1080)
	view.manual = true
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.add_child(view)
	await view.prepare(opts.world, "", opts.get("quality", "medium"))
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	rid = view.scene.get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(rid, true)
	await _frames(30)
	if opts.has("scan"):
		await _scan(float(opts.scan))
	if opts.has("ride"):
		for at: String in opts.ride.split(","):
			await _ride(float(at))
	if opts.has("at"):
		for at: String in opts.at.split(","):
			await _layers(float(at))
	quit()


func _frames(n: int) -> void:
	for i in n:
		await process_frame


func _info(what: RenderingServer.ViewportRenderInfo) -> int:
	return RenderingServer.viewport_get_render_info(rid, RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE, what)


## [GPU ms, render CPU ms, frame ms], medians over `n` frames.
func _sample(n: int) -> Array:
	var gpu := PackedFloat32Array()
	var cpu := PackedFloat32Array()
	var all := PackedFloat32Array()
	await _frames(5)
	var last := Time.get_ticks_usec()
	for i in n:
		await process_frame
		var now := Time.get_ticks_usec()
		all.append((now - last) / 1000.0)
		last = now
		gpu.append(RenderingServer.viewport_get_measured_render_time_gpu(rid))
		cpu.append(RenderingServer.viewport_get_measured_render_time_cpu(rid) + RenderingServer.get_frame_setup_time_cpu())
	return [_median(gpu), _median(cpu), _median(all)]


func _median(a: PackedFloat32Array) -> float:
	a.sort()
	return a[a.size() / 2]


func _load1() -> float:
	return FileAccess.open("/proc/loadavg", FileAccess.READ).get_line().get_slice(" ", 0).to_float()


func _scan(every: float) -> void:
	var rows := []
	var s := every * 0.5
	while s < view.route_length:
		view.settle(s)
		var m: Array = await _sample(12)
		rows.append([s, m[0], _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME),
			_info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME), view.route.scenery(s), m[1]])
		s += every
	print("SCAN %s: %d places, load %.1f" % [opts.world, rows.size(), _load1()])
	var g := rows.map(func(r: Array) -> float: return r[1])
	g.sort()
	print("gpu ms: median %.1f, p95 of places %.1f, max %.1f" % [g[g.size() / 2], g[g.size() * 95 / 100], g[-1]])
	for key: int in [1, 3, 2]:
		rows.sort_custom(func(a: Array, b: Array) -> bool: return a[key] > b[key])
		print("worst by ", {1: "gpu", 3: "triangles", 2: "draws"}[key])
		for r: Array in rows.slice(0, 6):
			print("  at %5d  gpu %5.1f  cpu %4.1f  draws %4d  tris %.2fM  %s" % [r[0], r[1], r[5], r[2], r[3] / 1e6, r[4]])


## Rides 200 m through `at` at 8 m/s, frame by frame as the clock runs, and
## says how long the frames took.
func _ride(at: float) -> void:
	view.settle(at - 100.0)
	await _frames(30)
	view.set_motion(8.0)
	view.silence_timeout = 0.0
	view.manual = false
	var frame := PackedFloat32Array()
	var gpu := PackedFloat32Array()
	var tris := 0
	var draws := 0
	var last := Time.get_ticks_usec()
	while view.ride_position < at + 100.0 and view.ride_position > at - 101.0:
		await process_frame
		var now := Time.get_ticks_usec()
		frame.append((now - last) / 1000.0)
		last = now
		gpu.append(RenderingServer.viewport_get_measured_render_time_gpu(rid))
		tris = maxi(tris, _info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME))
		draws = maxi(draws, _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME))
	view.manual = true
	frame.sort()
	gpu.sort()
	var n := frame.size()
	print("RIDE %s %d: frame p50 %.2f p95 %.2f, gpu p50 %.2f p95 %.2f, max %d draws %.2f Mtris, %d frames, load %.1f" % [
		opts.world, at, frame[n / 2], frame[n * 95 / 100], gpu[n / 2], gpu[n * 95 / 100], draws, tris / 1e6, n, _load1()])


## Which layer a node belongs to: its kind, or for the shared and set geometry
## the shader that draws it.
func _layer_of(n: GeometryInstance3D) -> String:
	if view.rider.is_ancestor_of(n):
		return "rider"
	var kind: String = n.get_meta("kind", "(other)")
	if not kind.begins_with("("):
		return kind
	var mat: Material = n.material_override
	if not mat and n is MeshInstance3D:
		mat = (n as MeshInstance3D).get_active_material(0)
	elif not mat and n is MultiMeshInstance3D:
		mat = (n as MultiMeshInstance3D).multimesh.mesh.surface_get_material(0)
	if mat is ShaderMaterial:
		return kind + " " + (mat as ShaderMaterial).shader.resource_path.get_file().get_basename()
	return kind


func _layers(at: float) -> void:
	view.settle(at)
	await _frames(20)
	var groups := {}
	for n: Node in view.scene.find_children("*", "GeometryInstance3D", true, false):
		var name := _layer_of(n)
		if not groups.has(name):
			groups[name] = []
		groups[name].append(n)
	var switches := {}  # name -> [turn off, turn on]
	for name: String in groups:
		var nodes: Array = groups[name]
		var hidden := []
		switches[name] = [func() -> void:
			hidden.clear()
			for n: Node3D in nodes:
				if n.visible:
					n.visible = false
					hidden.append(n),
			func() -> void:
				for n: Node3D in hidden:
					n.visible = true]
	var all := groups.keys()
	switches["= all but terrain+sky"] = [func() -> void:
		for name: String in all:
			if not name.begins_with("(terrain)"):
				switches[name][0].call(),
		func() -> void:
			for name: String in all:
				if not name.begins_with("(terrain)"):
					switches[name][1].call()]
	var env: Environment = view._env
	var vp := view.scene
	switches["= sky (flat colour)"] = [func() -> void: env.background_mode = Environment.BG_COLOR,
		func() -> void: env.background_mode = Environment.BG_SKY]
	var glow := env.glow_enabled
	switches["= glow off"] = [func() -> void: env.glow_enabled = false, func() -> void: env.glow_enabled = glow]
	var fog := env.fog_enabled
	switches["= fog off"] = [func() -> void: env.fog_enabled = false, func() -> void: env.fog_enabled = fog]
	var msaa := vp.msaa_3d
	switches["= msaa off"] = [func() -> void: vp.msaa_3d = Viewport.MSAA_DISABLED, func() -> void: vp.msaa_3d = msaa]
	for scale: float in [0.75, 0.25]:
		switches["= scale %.2f" % scale] = [func() -> void: vp.scaling_3d_scale = scale, func() -> void: vp.scaling_3d_scale = 1.0]
	var under: Array = view.world.get("_lit")
	switches["= ground and road drawn first"] = [func() -> void:
		for m: ShaderMaterial in under:
			m.render_priority = 0,
		func() -> void:
			for m: ShaderMaterial in under:
				m.render_priority = 1]
	var only: PackedStringArray = str(opts.get("only", "")).split(",", false)
	var blocks := int(opts.blocks)
	var base: Array = await _sample(60)
	var draws := _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME)
	var tris := _info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME)
	var rows := []
	for name: String in switches:
		if not only.is_empty() and not only.has(name):
			continue
		var saved := 0.0
		var diffs := PackedFloat32Array()
		var d := 0
		var t := 0
		for k in blocks:
			var a: Array = await _sample(20)
			switches[name][0].call()
			var b: Array = await _sample(20)
			d = _info(RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME)
			t = _info(RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME)
			switches[name][1].call()
			diffs.append(a[0] - b[0])
		saved = _median(diffs)
		var count := 0
		for n: Node in groups.get(name, []):
			if n is MultiMeshInstance3D:
				count += (n as MultiMeshInstance3D).multimesh.instance_count
		rows.append([name, saved, draws - d, tris - t, count])
	rows.sort_custom(func(a: Array, b: Array) -> bool: return a[1] > b[1])
	print("LAYERS %s at %d: whole frame gpu %.2f ms, cpu render %.2f ms, frame %.2f ms, %d draws, %.2f Mtris, load %.1f" % [
		opts.world, at, base[0], base[1], base[2], draws, tris / 1e6, _load1()])
	print("%-30s %9s %6s %8s %10s" % ["layer off", "gpu saved", "draws", "Mtris", "instances"])
	for r: Array in rows:
		print("%-30s %9.2f %6d %8.3f %10d" % [r[0], r[1], r[2], r[3] / 1e6, r[4]])
