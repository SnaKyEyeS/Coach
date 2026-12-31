class_name WorldView
extends Control
## The ride's 3D view as one node: instance world_view.tscn, give it a size,
## call `prepare`, then `set_motion` with every snapshot of the ride. It draws
## into a viewport of its own, takes no input, and keeps no global state. See
## README.md, "Embedding".

signal progress(value: float)  ## while preparing, 0 to 1
signal world_ready(info: Dictionary)  ## {world, length, loop, build_s}
signal lap(count: int)
signal error(message: String)

enum State { EMPTY, PREPARING, RIDING }

## The picture is laid out 1080 high and as wide as the view's shape asks; it is
## drawn at the view's size in screen pixels, up to this height.
const MAX_HEIGHT := 1080
const HANG_MS := 6  ## of a frame, for putting a built world into the scene
const HANG_NODES := 48  ## and no more than this many of them in one
const LONGEST_STALL := 5.0  ## s of a stall made up; past that the host is elsewhere
## How far into an open route the rider is drawn at its start.
const LEAD := 8.0
## A rider's name is asked for no further off than this, m from the eye: beyond
## it leaves, rock and banks hide him too often to tell.
const NAMED_WITHIN := 60.0
## The lower tier, for a machine or a world that cannot hold "medium".
const LOW := {"msaa": "0", "smaa": "1", "scale": "0.75", "density": "0.5", "range": "0.7", "no-glow": "1"}
## The level above "medium", for a dedicated graphics card: see core/high.gd.
const HIGH := {"msaa": "4", "sun-shadows": "1", "air": "1"}
const High := preload("high.gd")


## The share of the plants a ride at `quality` builds: what its cache is named by.
static func density_of(quality: String) -> float:
	var tier := LOW if quality == "low" else HIGH if quality == "high" else {}
	return float(tier.get("density", "1"))

## Cost knobs and switches, as the harness's flags: msaa, smaa, scale, density,
## range, no-glow, no-shadows, no-extras, no-fades, no-cache, sun-shadows, no-air, air, time,
## glow-more, contact, long-shadows. Set before
## `prepare`.
var options := {}
## A fixed drawing size in pixels; zero: follow the view's own size.
var render_size := Vector2i.ZERO
## Seconds without `set_motion` after which the rider stops; 0: never.
var silence_timeout := 3.0
## For capture tools: the view does not ride by itself.
var manual := false
## `prepare` only fills the geometry cache; no scene is made.
var cache_only := false

var state := State.EMPTY
var paused := false
## A race's camera: the eye moved by this many metres right and up from where
## the world's is while there are riders. Zero is the world's own.
var race_camera := Vector2.ZERO
## Where the rider is, metres from the route's start.
var ride_position: float:
	get:
		return _s
var route_length: float:
	get:
		return route.length if route else 0.0
var lap_count := 0

var route: Route
var land: Landscape
var world: World
var settings: Dictionary
var planting: Planting
var rider: Rider
var camera: Camera3D
var scene: SubViewport  ## what is drawn, for captures
var riders: Riders  ## the others of a race; null without one
var build_seconds := 0.0
var cache_path := ""
var stages := {}  ## where the build time went, ms

var _root: Node3D
var _sky_material: Material
var _waiting: Array[Node] = []  ## built, not yet in the scene
var _content: Node3D  ## what the world built, under _root
var _screen: TextureRect
var _layer: CanvasLayer
var _fade: ColorRect
var _sun: DirectionalLight3D
var _air := 0.0  ## density of the lit haze under a full canopy; 0: none
var _env: Environment
var _frame := RideCamera.new()
var _free := Rect2()  ## in the view's own units; empty: the default
var _gap := Rect2()
var _told: Array = []  ## the latest field, for a world not yet built
var _lateral := RideCamera.LATERAL
var _shift := Vector2.ZERO  ## of the eye, on its way to race_camera
var _placed := false  ## he has taken his place in the field from "me"
var _expects := false  ## expect_riders
var _kit: Riders.Kit
var _gantries: Array = []  ## as told, for a world not yet built
var _gates: Node3D  ## the gantries of a race; null without any
var _gate_paint: Material  ## this world's, made once
var _car_told := {}  ## the latest lead car, for a world not yet built
var lead_car: LeadCar  ## the car of a race's neutral start; null without one
var _car_paint: Material  ## this world's, made once
var _s := 0.0
var _speed := 0.0
var _app_grade := NAN
var _cadence := -1.0
var _quiet := 0.0
var _ticks := 0  ## when the position was last brought up to date, us; 0: not yet
var _owed := 0.0  ## s the clock is ahead of the frames' deltas
var _minutes := 0.0
var _clock_due := 0.0
var _job := 0  ## bumped by every prepare and release; an older build gives up
var _build: WorldBuild  ## the one under way, or the one shown


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	focus_mode = Control.FOCUS_NONE
	clip_contents = true


## Builds `world_id` over its own route or `route_file`, at quality "high",
## "medium" or "low", with the rider `from` metres in. Takes some frames: await it, or
## wait for `world_ready` or `error`. A second call replaces the first. The work
## is done on a thread; the caller's frames go on.
func prepare(world_id: String, route_file := "", quality := "medium", from := 0.0) -> void:
	# A race told or expected before its world is built stays.
	var told := _told
	var expects := _expects
	var gantries := _gantries
	var car := _car_told
	release()
	_car_told = car
	_told = told
	_expects = expects
	_gantries = gantries
	var job := _job
	state = State.PREPARING
	var t0 := Time.get_ticks_msec()
	stages = {}
	progress.emit(0.0)
	await get_tree().process_frame
	# A build given up must end first: two would share the engine's caches.
	while job == _job and WorldBuild.any_retired():
		await get_tree().process_frame
	if job != _job:
		return
	var opts := options.duplicate()
	if quality == "low":
		opts.merge(LOW)
	elif quality == "high":
		opts.merge(HIGH)
	if opts.has("no-shadows"):
		opts.erase("sun-shadows")
	if opts.has("no-air"):
		opts.erase("air")
	var build := WorldBuild.new(world_id, route_file, quality, opts, cache_only)
	# Loaded beforehand, a few ms of each frame: see WorldBuild on what a task
	# may not do. Not with load_threaded_request: that left a dozen objects
	# alive at exit for each world (tools/check_leaks.sh).
	var slice := Time.get_ticks_usec()
	for path in WorldBuild.sources(world_id):
		build.held.append(load(path))
		if Time.get_ticks_usec() - slice > HANG_MS * 1000:
			await get_tree().process_frame
			if job != _job:
				return
			slice = Time.get_ticks_usec()
	if job != _job:
		return
	_build = build
	build.start()
	while build.running():
		progress.emit(build.progress)
		await get_tree().process_frame
		if job != _job:
			return
	build.join()
	stages = build.stages
	cache_path = build.cache_path
	if build.error:
		_fail(build.error)
		return
	world = build.world
	route = build.route
	land = build.land
	settings = build.settings
	_sky_material = build.sky
	planting = build.planting
	_s = clampf(from, 0.0, route.length)
	if cache_only:
		# Nothing to draw: the caller is told when the cache is on disk.
		while build.busy():
			await get_tree().process_frame
			if job != _job:
				return
		build.discard()
		_build = null
		state = State.EMPTY
	else:
		var t := Time.get_ticks_msec()
		_stage(opts)
		await get_tree().process_frame
		if job != _job:
			return
		# The camera first, then the world a little at a time in front of it,
		# drawn but not yet shown: what the first sight of each thing costs the
		# GPU is spread over those frames too.
		_waiting = build.content.get_children()
		for n in _waiting:
			build.content.remove_child(n)
		_content = build.content
		_root.add_child(_content)
		build.content = null
		rider = build.rider
		build.rider = null
		_finish_stage(opts)
		_place(0.0, true)
		if not await _hang(job):
			return
		if _expects or not _told.is_empty():
			if not await _make_riders(job):
				return
		_screen.visible = true
		state = State.RIDING
		_place(0.0, true)
		set_riders(_told)
		_make_gantries()
		set_car(_car_told)
		stages["stage"] = Time.get_ticks_msec() - t
	build_seconds = (Time.get_ticks_msec() - t0) / 1000.0
	progress.emit(1.0)
	world_ready.emit({"world": world_id, "length": route.length, "loop": route.loop, "build_s": build_seconds})


## Puts the built nodes into the scene a few a frame: entering the tree and
## being drawn for the first time are the main thread's work. False if this
## prepare has been given up (release() frees what was still waiting).
func _hang(job: int) -> bool:
	var total := _waiting.size()
	var i := 0
	while i < total:
		var until := Time.get_ticks_usec() + HANG_MS * 1000
		var most := mini(i + HANG_NODES, total)
		while i < most and Time.get_ticks_usec() < until:
			_content.add_child(_waiting[i])
			i += 1
		progress.emit(0.95 + 0.04 * i / total)
		await get_tree().process_frame
		if job != _job:
			return false
	_waiting = []
	# The last ones are drawn before anything is shown.
	for k in 3:
		await get_tree().process_frame
		if job != _job:
			return false
	return true


## The latest reading of the ride: speed m/s; cadence rev/min (below 0 unknown,
## 0 coasting); grade as rise over run, NAN to take the road's; distance in
## metres since the route's start, laps included, NAN to let the view count.
func set_motion(speed: float, cadence := -1.0, grade := NAN, distance := NAN) -> void:
	# A distance after a long frame: ride the time of the frame first, so that
	# it is compared with where the rider is now.
	var now := Time.get_ticks_usec()
	if state == State.RIDING and not paused and not is_nan(distance) and _ticks and now - _ticks > 200000:
		ride(0.0, minf((now - _ticks) / 1e6, LONGEST_STALL))
		_ticks = now
		_owed = 0.0
	_speed = clampf(speed, 0.0, 30.0)
	_cadence = clampf(cadence, 0.0, 200.0) if cadence >= 0.0 else -1.0
	_app_grade = clampf(grade, -0.3, 0.3) if not is_nan(grade) else NAN
	_quiet = 0.0
	if rider:
		rider.cadence = _cadence
	if state == State.RIDING and not is_nan(distance):
		_follow(distance)


## A race is coming. What its riders are drawn with is made now, a piece a
## frame (before the world is shown, if it is not built yet), so that the first
## telling costs no stall. A ride without a race pays nothing for it.
func expect_riders() -> void:
	_expects = true
	if state == State.RIDING:
		_make_riders(_job)


## The meshes (once a process), the materials (once a world) and one drawing of
## them with nothing to show. False if the prepare was given up meanwhile.
func _make_riders(job: int) -> bool:
	for level: int in RiderMesh.Level.values():
		RiderMesh.get_level(level)
		await get_tree().process_frame
		if job != _job:
			return false
	if not _kit:
		_kit = Riders.Kit.new(world)
		var first := Riders.new(_kit, world, route)
		first.warm(rider.global_position)
		_root.add_child(first)
		for i in 3:
			await get_tree().process_frame
			if job != _job:
				return false
		first.free()
		# A telling may have come meanwhile: the materials hold the last
		# texture they were given.
		if riders:
			riders.take_materials()
	return true


## The gantries of a race, per gantry {kind: "finish" or "flamme_rouge", at_m
## (metres since the route's start, every lap counted)}; an empty list takes them
## down. On a route that closes they stand at their place every lap.
func set_gantries(list: Array) -> void:
	if list == _gantries:
		return
	_gantries = list.duplicate(true)
	if state == State.RIDING:
		_make_gantries()


func _make_gantries() -> void:
	if _gates:
		_root.remove_child(_gates)
		_gates.free()
		_gates = null
	if _gantries.is_empty():
		return
	if not _gate_paint:
		_gate_paint = world.gantry_material()
	_gates = Node3D.new()
	_gates.name = "Gantries"
	var style := world.gantry_style()
	for one: Dictionary in _gantries:
		var at := float(one.at_m)
		at = fposmod(at, route.length) if route.loop else clampf(at, 0.0, route.length)
		var gate := MeshInstance3D.new()
		gate.name = str(one.kind)
		gate.mesh = Gantry.mesh(str(one.kind), style, _gate_paint)
		gate.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		# Where the riders are drawn, so that they pass under it when they are there.
		gate.transform = Gantry.placed(route, _drawn(at))
		_gates.add_child(gate)
	_root.add_child(_gates)
	_render_once()


## The car that leads a race's neutral start, as the application tells it: {rear_m
## (metres since the route's start as the riders' along_m), aside_m, length_m,
## speed_mps}; an empty one takes it away. It is drawn as far from the rider as
## the application has them apart, like the other riders.
func set_car(car: Dictionary) -> void:
	_car_told = car.duplicate()
	if state != State.RIDING:
		return
	if _car_told.is_empty():
		if lead_car:
			_root.remove_child(lead_car)
			lead_car.free()
			lead_car = null
			_render_once()
		return
	if not lead_car:
		if not _car_paint:
			_car_paint = world.lead_car_material()
		lead_car = LeadCar.of(world, route, _car_paint)
		_root.add_child(lead_car)
	lead_car.tell(_car_told)
	_stand_car()
	_render_once()


## A view that stands still draws one more picture.
func _render_once() -> void:
	if scene and paused:
		scene.render_target_update_mode = SubViewport.UPDATE_ONCE


func _stand_car() -> void:
	if not lead_car:
		return
	var me: RiderField.Ride = riders.field.riders.get(RiderField.SELF) if riders else null
	lead_car.stand(_s, me, _drawn)


## The riders of a race, as the application tells them: per rider {id, along_m
## (metres since the route's start, every lap counted), aside_m (right of the
## middle of the road), speed_mps} and, where known, power_w, cadence (rev/min)
## and colour (the index of the jersey). The rider himself is among them as
## "me": he is not drawn a second time, the others are placed by how far they
## are from him, and he rides on his own side of the road and sprints as they
## do. Without him they are placed by along_m alone. Tell it five times a
## second or so; an empty list ends the race. He is still ridden by
## `set_motion`, whose distance is in a race his place on the course.
func set_riders(list: Array) -> void:
	_told = list.duplicate(true)
	if state != State.RIDING:
		return
	if _told.is_empty():
		if riders:
			_root.remove_child(riders)
			riders.free()
			riders = null
			_placed = false
		return
	var new := not riders
	if new:
		if not _kit:
			_kit = Riders.Kit.new(world)
		riders = Riders.new(_kit, world, route)
		_root.add_child(riders)
		rider.pose.may_rest = true
	riders.tell(_told)
	var me: RiderField.Ride = riders.field.riders.get(RiderField.SELF)
	# The first word of where he is: there at once, as the others are.
	var take_place := me != null and not _placed
	if take_place:
		_placed = true
		_lateral = RiderField.lateral(me.aside)
		if me.speed < RiderPose.STOPPED:
			rider.pose.halt()
			rider.advance(0.0, 0.0)
	if new:
		_shift = race_camera
		riders.settle(_s)
	if new or take_place:
		_place(0.0, true)


## Where on this control a rider's head is, for his name: {point, visible,
## distance (m from the eye)}. Not visible: off the picture, behind the eye,
## left out for being in the way, beyond NAMED_WITHIN, or behind the ground (not
## behind trees, rocks or houses). "me" is the rider himself.
func head_point(id: String) -> Dictionary:
	var out := {"point": Vector2.ZERO, "visible": false, "distance": 0.0}
	if state != State.RIDING:
		return out
	var head := Vector3.ZERO
	if id == RiderField.SELF:
		head = rider.global_transform * (rider.pose.parts()[RiderPose.Part.UPPER] * Riders.HEAD)
		out.visible = true
	elif riders:
		var found := riders.head(id)
		head = found[0]
		out.visible = found[1]
	if not out.visible or camera.is_position_behind(head):
		out.visible = false
		return out
	var picture := Vector2(scene.size)
	var at := camera.unproject_position(head)
	out.point = _on_control(at)
	out.distance = camera.global_position.distance_to(head)
	out.visible = Rect2(Vector2.ZERO, picture).has_point(at) and out.distance <= NAMED_WITHIN and _clear(camera.global_position, head)
	return out


## Where on this control the lead car's roof sign is, for who must not cover it;
## null without a car in front of the eye.
func car_sign_rect() -> Variant:
	if state != State.RIDING or not lead_car or not lead_car.visible:
		return null
	var rect := Rect2()
	for i in 8:
		var corner := lead_car.global_transform * lead_car.sign_box.get_endpoint(i)
		if camera.is_position_behind(corner):
			return null
		var at := _on_control(camera.unproject_position(corner))
		rect = Rect2(at, Vector2.ZERO) if i == 0 else rect.expand(at)
	return rect


## A point of the picture that is rendered, on this control.
func _on_control(at: Vector2) -> Vector2:
	var picture := Vector2(scene.size)
	if size.x <= 0.0 or size.y <= 0.0:
		return at
	var k := minf(size.x / picture.x, size.y / picture.y)
	return (size - picture * k) * 0.5 + at * k


## No ground between `from` and `to`.
func _clear(from: Vector3, to: Vector3) -> bool:
	# A flat land with no heights of its own (World.land_rules, "own_relief"
	# without a Landscape to tell them): nothing of it can be in the way.
	if land.get_script() == Landscape and land.rules.get("own_relief", false):
		return true
	var steps := ceili(from.distance_to(to) / 4.0)
	for i in range(1, steps):
		var p := from.lerp(to, float(i) / steps)
		# Not over the road itself, whose ground the land does not always tell.
		if route.nearest(p.x, p.z, 8.0)[0] > 4.0 and land.height(p.x, p.z) > p.y + 0.2:
			return false
	return true


## The band the interface leaves clear, in this control's own coordinates.
func set_free_rect(rect: Rect2) -> void:
	_free = rect


## The hole below it where the rider's wheels may sit, likewise.
func set_gap(rect: Rect2) -> void:
	_gap = rect


## Minutes into the ride, for a world whose light moves.
func set_clock(minutes: float) -> void:
	_minutes = minutes
	_clock_due = 0.0


## Stops riding and drawing; the last picture stays.
func pause() -> void:
	if paused:
		return
	paused = true
	# In a race everybody waits: the picture left has them standing.
	var race := riders != null and state == State.RIDING
	if race:
		rider.pose.halt()
		rider.advance(0.0, 0.0)
		riders.halt()
		_place(0.0, false)
	if scene:
		scene.render_target_update_mode = SubViewport.UPDATE_ONCE if race else SubViewport.UPDATE_DISABLED


func resume() -> void:
	paused = false
	if scene:
		scene.render_target_update_mode = SubViewport.UPDATE_ALWAYS


## Frees the scene and everything built for it, also in the middle of
## `prepare`, and returns at once: a build still running is told to stop and
## is collected when it has. The node itself stays and can prepare again.
func release() -> void:
	_job += 1
	state = State.EMPTY
	for n: Node in _waiting:
		if is_instance_valid(n) and not n.get_parent():
			n.free()
	_waiting = []
	for n: Node in [scene, _screen]:
		if n:
			remove_child(n)
			n.free()
	if _build:
		_build.retire()
		_build = null
	scene = null
	_screen = null
	_root = null
	_content = null
	_layer = null
	_fade = null
	_sun = null
	_env = null
	_sky_material = null
	rider = null
	riders = null
	_gates = null
	_gate_paint = null
	_gantries = []
	_car_told = {}
	lead_car = null
	_car_paint = null
	_told = []
	_expects = false
	_kit = null
	_placed = false
	_shift = Vector2.ZERO
	_lateral = RideCamera.LATERAL
	camera = null
	planting = null
	land = null
	route = null
	world = null
	settings = {}
	lap_count = 0
	_frame = RideCamera.new()


func _exit_tree() -> void:
	release()


func _fail(message: String) -> void:
	release()
	push_error(message)
	error.emit(message)


## The viewport, its light and air; the world's meshes go in next.
func _stage(opts: Dictionary) -> void:
	scene = SubViewport.new()
	scene.own_world_3d = true
	scene.handle_input_locally = false
	scene.gui_disable_input = true
	scene.size = render_size if render_size != Vector2i.ZERO else Vector2i(1920, 1080)
	scene.render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(scene)
	_root = Node3D.new()
	scene.add_child(_root)

	_sun = DirectionalLight3D.new()
	_sun.basis = Basis.looking_at(-_to_sun())
	_sun.light_color = settings.sun.colour
	_sun.shadow_enabled = settings.get("shadows", false) and not opts.has("no-shadows")
	_sun.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	_sun.directional_shadow_max_distance = 85.0
	_root.add_child(_sun)

	var sky := Sky.new()
	sky.sky_material = _sky_material
	sky.radiance_size = Sky.RADIANCE_SIZE_32
	_env = Environment.new()
	_env.background_mode = Environment.BG_SKY
	_env.sky = sky
	_env.reflected_light_source = Environment.REFLECTION_SOURCE_DISABLED
	var fog: Dictionary = settings.fog
	_env.fog_enabled = true
	_env.fog_mode = Environment.FOG_MODE_DEPTH
	_env.fog_light_color = fog.colour
	_env.fog_depth_begin = fog.begin
	_env.fog_depth_end = fog.end
	_env.fog_depth_curve = fog.curve
	_env.fog_density = fog.max
	_env.fog_sun_scatter = fog.scatter
	_env.fog_sky_affect = 0.0
	# Linear, so that the screen shows the worlds' own colours.
	_env.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	if settings.get("glow", 0.0) > 0.0 and not opts.has("no-glow"):
		_env.glow_enabled = true
		_env.glow_intensity = settings.glow
		_env.glow_bloom = 0.05
		_env.glow_blend_mode = Environment.GLOW_BLEND_MODE_SOFTLIGHT
		_env.glow_hdr_threshold = 0.8
	# The candidates for the high level (tools/bench_high.sh), off unless asked.
	if opts.has("glow-more"):
		_env.glow_enabled = true
		_env.glow_intensity = 1.6
		_env.glow_bloom = 0.12
		_env.glow_blend_mode = Environment.GLOW_BLEND_MODE_SCREEN
		_env.glow_hdr_threshold = 0.45
	var long := opts.has("long-shadows")
	High.sharp(opts.has("sun-shadows"), long)
	if opts.has("sun-shadows"):
		var look: Dictionary = settings.get("high", {}).duplicate()
		if long:
			look.merge({"elevation": 32.0, "reach": 80.0}, true)
		High.sun(_sun, _to_sun(), look)
	_air = 0.0
	if opts.has("air"):
		_air = High.air(_env, _sun, settings.get("high", {}).get("air", {}))
	var we := WorldEnvironment.new()
	we.environment = _env
	_root.add_child(we)


## The rider, the camera, and the picture on the control.
func _finish_stage(opts: Dictionary) -> void:
	rider.cadence = _cadence
	_root.add_child(rider)
	camera = Camera3D.new()
	camera.fov = settings.get("fov", 62.0)
	camera.near = 0.15
	camera.far = 14000.0
	_root.add_child(camera)
	scene.msaa_3d = {"0": Viewport.MSAA_DISABLED, "2": Viewport.MSAA_2X, "4": Viewport.MSAA_4X,
		"8": Viewport.MSAA_8X}[opts.get("msaa", "2")]
	scene.screen_space_aa = Viewport.SCREEN_SPACE_AA_SMAA if opts.has("smaa") else Viewport.SCREEN_SPACE_AA_DISABLED
	var scale_3d := float(opts.get("scale", "1"))
	scene.scaling_3d_scale = scale_3d
	scene.scaling_3d_mode = Viewport.SCALING_3D_MODE_FSR if scale_3d < 1.0 and RenderingServer.get_current_rendering_method() == "forward_plus" else Viewport.SCALING_3D_MODE_BILINEAR

	_layer = CanvasLayer.new()
	scene.add_child(_layer)
	_fade = ColorRect.new()
	_fade.color = Color(0, 0, 0, 0)
	_fade.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_layer.add_child(_fade)

	_screen = TextureRect.new()
	_screen.visible = false
	_screen.texture = scene.get_texture()
	_screen.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_screen.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	_screen.set_anchors_preset(Control.PRESET_FULL_RECT)
	_screen.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_screen)
	scene.render_target_update_mode = SubViewport.UPDATE_DISABLED if paused else SubViewport.UPDATE_ALWAYS
	_fit()


## Follows the control's size in screen pixels and lays out the tiles' rects.
func _fit() -> void:
	var shape := Vector2(render_size) if render_size != Vector2i.ZERO else size
	if shape.x < 1.0 or shape.y < 1.0:
		shape = Vector2(1920, 1080)
	var pixels := render_size
	if render_size == Vector2i.ZERO:
		var k := get_viewport().get_final_transform().get_scale() * get_global_transform().get_scale()
		var h := minf(shape.y * absf(k.y), MAX_HEIGHT)
		pixels = Vector2i(maxi(roundi(h * shape.x / shape.y), 2), maxi(roundi(h), 2))
	if scene.size != pixels:
		scene.size = pixels
	var picture := Vector2(RideCamera.SIZE.y * shape.x / shape.y, RideCamera.SIZE.y)
	_frame.size = picture
	# The host's rectangles are in the control's units; the picture is 1080 high.
	var unit := picture.y / (size.y if size.y >= 1.0 else picture.y)
	var side := Vector2((picture.x - RideCamera.SIZE.x) * 0.5, 0)
	_frame.free = Rect2(_free.position * unit, _free.size * unit) if _free.has_area() \
		else Rect2(Vector2(0, RideCamera.FREE.position.y), Vector2(picture.x, RideCamera.FREE.size.y))
	_frame.gap = Rect2(_gap.position * unit, _gap.size * unit) if _gap.has_area() \
		else Rect2(RideCamera.GAP.position + side, RideCamera.GAP.size)
	_fade.size = Vector2(pixels)


## The picture's clear band and hole as the camera uses them, 1080 high.
func frame_rects() -> Array:
	return [_frame.free, _frame.gap]


func _process(delta: float) -> void:
	if state != State.RIDING:
		return
	_fit()
	# The engine caps `delta`, so after a long frame it says less time passed
	# than did: the road ridden meanwhile is made up from the clock.
	# Small differences are the engine smoothing its steps, or repaying them.
	var now := Time.get_ticks_usec()
	if _ticks:
		_owed += (now - _ticks) / 1e6 - delta
	_ticks = now
	if manual or paused:
		_owed = 0.0
		return
	var extra := 0.0
	if absf(_owed) > 0.15:
		extra = clampf(_owed, -delta, LONGEST_STALL)
		_owed = 0.0
	ride(delta, extra)


func _notification(what: int) -> void:
	# Time the host stopped the view on purpose is not owed.
	if what == NOTIFICATION_UNPAUSED or what == NOTIFICATION_ENABLED:
		_ticks = 0
		_owed = 0.0


## One frame of riding: the position, the seam, the light, the rider and the
## camera. The view calls it itself; capture tools call it with their own clock.
func ride(delta: float, extra := 0.0) -> void:
	_quiet += delta
	if silence_timeout > 0.0 and _quiet > silence_timeout:
		_speed = 0.0
	_minutes += delta / 60.0
	var step := _speed * maxf(delta + extra, 0.0)
	_s += step
	if _s >= route.length:
		if route.loop:
			# Round again: the same place, so nothing to snap.
			_s -= route.length
			_count_lap()
		else:
			# The route does not close: the jump back happens in the dark.
			_s = route.length
			if _fade.color.a >= 1.0:
				_s = 0.0
				_count_lap()
				_place(0.0, true)
	var seam := 1.0 if not route.loop and _s >= route.length - _speed * 1.0 and _speed > 0.0 else 0.0
	_fade.color.a = move_toward(_fade.color.a, seam, delta * 1.2)
	advance(step, delta)


## One step of the rider and camera for `distance` metres already counted into
## the position; capture tools call it directly.
func advance(distance: float, delta: float) -> void:
	_move_clock(delta)
	_race(delta)
	rider.advance(distance, delta)
	_place(delta, false)


## One frame at `s`, the camera where it would be there: for a lap ridden
## faster than the rider could.
func glide(s: float, delta: float) -> void:
	jump(s)
	_move_clock(delta)
	_race(delta)
	rider.advance(_speed * delta, delta)
	_place(delta, true)


## Puts the rider at `s` in the posture he would have there.
func settle(s: float) -> void:
	_s = s
	# A still shows the hour set_clock named: nothing rides to move the light.
	_clock_due = 0.0
	_move_clock(0.0)
	_fit()
	if riders:
		var me: RiderField.Ride = riders.field.riders.get(RiderField.SELF)
		_lateral = RiderField.lateral(me.aside) if me else RideCamera.LATERAL
		riders.settle(_s)
		rider.pose.sprinting = false
		_shift = race_camera
	if lead_car:
		lead_car.settle()
	_place(0.0, true)
	# In a race at the speed he is told to have: at rest he stands.
	var step := 0.6
	var told: RiderField.Ride = riders.field.riders.get(RiderField.SELF) if riders else null
	if told:
		step = told.speed * 0.12
	for i in 25:
		rider.advance(step, 0.12)
	_place(0.0, true)


## The field's part of a step, before the rider's: he too rides where the
## application has him across the road, and sprints by the same rule.
func _race(delta: float) -> void:
	var goal := RideCamera.LATERAL
	var sprinting := false
	if riders:
		riders.advance(delta, _s)
		var me: RiderField.Ride = riders.field.riders.get(RiderField.SELF)
		if me:
			goal = RiderField.lateral(me.aside)
			sprinting = me.sprinting()
	rider.pose.sprinting = sprinting
	rider.pose.may_rest = riders != null
	if lead_car:
		lead_car.advance(delta)
	_lateral = move_toward(_lateral, goal, RiderField.SIDEWAYS * delta)
	_shift = _shift.move_toward(race_camera if riders else Vector2.ZERO, RiderField.SIDEWAYS * delta)


## Moves to `s` without riding there.
func jump(s: float) -> void:
	_s = fposmod(s, route.length) if route.loop else clampf(s, 0.0, route.length)


func _count_lap() -> void:
	lap_count += 1
	lap.emit(lap_count)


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


## Azimuth as on a compass, north being -z.
func _to_sun() -> Vector3:
	var az := deg_to_rad(settings.sun.azimuth)
	var el := deg_to_rad(settings.sun.elevation)
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


## Moves a world's light along its keyed states, a few times a minute.
func _move_clock(delta: float) -> void:
	_clock_due -= delta
	if _clock_due > 0.0:
		return
	_clock_due = float(options.get("clock-step", "2"))
	var keys := world.clock_keys()
	if keys.is_empty():
		return
	var now := World.clock_state(keys, _minutes)
	if now.has("sun"):
		settings.sun.merge(now.sun, true)
		_sun.basis = Basis.looking_at(-_to_sun())
		_sun.light_color = settings.sun.colour
	if now.has("fog"):
		_env.fog_light_color = now.fog
	world.apply_clock(now)


## Puts the rider at `_s` and the camera behind him.
func _place(delta: float, snap: bool) -> void:
	var s := _drawn(_s)
	var stand := Riders.on_road(route, s, _lateral)
	var at: Vector3 = stand[0]
	var tilt: Vector3 = stand[1]
	rider.set_ride(stand[3] if is_nan(_app_grade) else _app_grade, stand[2])
	var basis := Basis.looking_at(tilt, Vector3.UP) * Basis(Vector3.BACK, rider.throw - rider.roll)
	rider.global_transform = Transform3D(basis, at)
	rider.cast_shadow(_to_sun(), Transform3D(Basis.looking_at(tilt, Vector3.UP), at),
		world.shadow_amount(s))
	var canopy := land.canopy(s)
	world.minutes = _minutes
	world.update(s, canopy)
	if _air > 0.0:
		High.breathe(_env, _air, canopy, delta if not snap else 0.0)
	var vista := _vista(s)
	_frame.lateral = _lateral
	_frame.shift = _shift
	_frame.place(route, s, world.camera_rig(), camera.fov, vista, land.open_side(s) if vista > 0.0 else 0.0,
		world.camera, delta, snap)
	camera.look_at_from_position(_frame.eye, _frame.target)
	_stand_car()
	if riders:
		riders.draw(camera, _s, rider.global_transform, _drawn, _to_sun(), 0.0 if snap else delta)


## Where metres `s` of the route are drawn. An open route has no road behind its
## first metre, where the eye would be: a rider there is drawn LEAD metres in,
## and the difference runs out over the route.
func _drawn(s: float) -> float:
	return s if route.loop else s + LEAD * (1.0 - s / route.length)


func _vista(s: float) -> float:
	var v := 0.0
	for k in range(-2, 3):
		v += settings.get("vista", {}).get(route.scenery(s + k * 20.0), 0.0)
	return v / 5.0
