class_name LeadCar
extends Node3D
## The car that leads a race's neutral start: one builder, each world names its
## model and its paint (`World.lead_car_style`) and the material its built things
## are drawn with (`World.lead_car_material`). A roof sign reads RACE; there is
## nothing else on the roof.
##
## Five draw calls: the body (the world's material), the sign's letters and the
## tail lamps (unlit, so that they read with the sun ahead), a flat shadow, and
## one for each axle, whose wheels turn with the car's speed.
##
## The application says where its rear is, how long it is and how far aside;
## between two tellings it glides as the riders do (RiderField). This node is the
## car's own space: x to the driver's right, y up from the road, the nose to -z,
## the middle of the car at z = 0, the rear bumper at z = length / 2.

## A rider is drawn with his origin where the application has him, and his front
## tyre so far ahead of that (RiderPose.FRONT and the wheel's radius). The car is
## drawn so much further on, so that its bumper is as far from his wheel on the
## screen as the application has it.
const RIDER_NOSE := -RiderPose.FRONT.z + RiderPose.WHEEL
## It is dropped by the application when it is some 500 m ahead. Before that it
## shrinks away between these, m ahead of the rider, so that it does not vanish
## at once: at that distance it is a few pixels and no change of size is seen.
const SHRINKS_FROM := 350.0
const SHRINKS_TO := 480.0
## How far over the road's line the tyres stand (riders: 0.03).
const LIFT := 0.02

const WIDE := 1.62
const TYRE := Color("#20222a")
const HUB := Color("#cfcabb")
const TRIM := Color("#2b2d34")
const GLASS := Color("#27404c")
const GLINT := Color("#5b7d88")
const PLATE := Color("#e8e4d4")
const TAIL := Color("#e8402c")
const BLINK := Color("#f4a02c")
const SIGN_FRAME := Color("#f4c32c")
const SIGN_DARK := Color("#22242c")
const SIGN_INK := Color("#ffd84a")
const WOOD := Color("#8a5a32")
const WOOD_LIGHT := Color("#e0b876")

## The models: a world names one (`kind`).
const KINDS: Array[String] = ["estate", "pickup", "rally", "van", "bus", "offroad", "saloon", "woodie", "round"]

## RACE in blocks, as Gantry.GLYPHS: per letter its width and convex outlines
## in parts of the letter's height.
const GLYPHS := {
	"R": [0.68, [[[0, 0], [0.22, 0], [0.22, 1], [0, 1]], [[0.22, 0.79], [0.68, 0.79], [0.68, 1], [0.22, 1]],
		[[0.46, 0.55], [0.68, 0.55], [0.68, 0.79], [0.46, 0.79]], [[0.22, 0.4], [0.68, 0.4], [0.68, 0.58], [0.22, 0.58]],
		[[0.24, 0.4], [0.49, 0.4], [0.7, 0], [0.45, 0]]]],
	"A": [0.72, [[[0, 0], [0.22, 0], [0.22, 0.8], [0, 0.8]], [[0.5, 0], [0.72, 0], [0.72, 0.8], [0.5, 0.8]],
		[[0.0, 0.8], [0.72, 0.8], [0.55, 1], [0.17, 1]], [[0.22, 0.32], [0.5, 0.32], [0.5, 0.52], [0.22, 0.52]]]],
	"C": [0.64, [[[0, 0], [0.22, 0], [0.22, 1], [0, 1]], [[0.22, 0.79], [0.64, 0.79], [0.64, 1], [0.22, 1]],
		[[0.22, 0], [0.64, 0], [0.64, 0.21], [0.22, 0.21]]]],
	"E": [0.6, [[[0, 0], [0.22, 0], [0.22, 1], [0, 1]], [[0.22, 0.79], [0.6, 0.79], [0.6, 1], [0.22, 1]],
		[[0.22, 0.4], [0.5, 0.4], [0.5, 0.61], [0.22, 0.61]], [[0.22, 0], [0.6, 0], [0.6, 0.21], [0.22, 0.21]]]],
}

var length := 4.7
var kind := ""
## The wheels' radius and the two axles' z in the car's space, front first.
var wheel_radius := 0.31
var axles: Array[float] = [-1.5, 1.5]
## The roof sign in the car's space, for who must not cover it.
var sign_box: AABB
## Where the application has its rear, gliding between two tellings.
var field := RiderField.new()

var _axle_nodes: Array[Node3D] = []
var _turned := 0.0
var _route: Route
var _aside := 0.0
var _materials: Array  ## [body, sign, shadow]
var _style: Dictionary


## A world's own car, drawn with `material` (World.lead_car_material, made once a
## world): its paint taken as linear if its built things' is, its shadow that of
## its riders.
static func of(world: World, route: Route, material: Material) -> LeadCar:
	var style := world.lead_car_style()
	style.linear = world.gantry_style().get("linear", false)
	var own := world.rider_material("shadow") as ShaderMaterial
	if own:
		var colour: Variant = own.get_shader_parameter("colour")
		if colour == null:
			colour = own.get_shader_parameter("shadow_colour")
		var strength: Variant = own.get_shader_parameter("strength")
		if strength == null:
			strength = own.get_shader_parameter("shadow_strength")
		if colour is Color:
			style.shadow = Color(colour, float(strength) * 0.85 if strength != null else 0.45)
	return LeadCar.new(route, style, material)


## `style`: {kind, paint, roof, linear, shadow: Color}; `material` is the world's
## for built things, showing the vertex colour.
func _init(route: Route, style: Dictionary, material: Material) -> void:
	name = "LeadCar"
	_route = route
	_style = style
	var lamp := StandardMaterial3D.new()
	lamp.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	lamp.cull_mode = BaseMaterial3D.CULL_DISABLED
	lamp.vertex_color_use_as_albedo = true
	lamp.vertex_color_is_srgb = true
	var shade := StandardMaterial3D.new()
	shade.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	shade.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	shade.cull_mode = BaseMaterial3D.CULL_DISABLED
	shade.albedo_color = style.get("shadow", Color(0.06, 0.07, 0.12, 0.45))
	_materials = [material, lamp, shade]
	visible = false


## What the application tells of it: {rear_m, aside_m, length_m, speed_mps}.
func tell(car: Dictionary) -> void:
	var long := float(car.get("length_m", length))
	if get_child_count() == 0 or not is_equal_approx(long, length):
		length = long
		_make()
	_aside = float(car.get("aside_m", 0.0))
	field.tell([{"id": "car", "along_m": car.get("rear_m"), "aside_m": _aside, "speed_mps": car.get("speed_mps", 0.0)}])


## Glides on, and turns the wheels by the road it has covered.
func advance(delta: float) -> void:
	var ride: RiderField.Ride = field.riders.get("car")
	if ride == null:
		return
	var before := ride.along
	field.advance(delta)
	_turned = fposmod(_turned + (ride.along - before) / wheel_radius, TAU)
	for axle in _axle_nodes:
		axle.rotation.x = -_turned


## Everyone where he was told to be, for a still.
func settle() -> void:
	field.snap()


## Stands it on the road. `s` is where the rider himself is drawn from, metres
## along the route, and `me` where the application has him (null without a
## field): it is as far from him as the application has them apart, as the other
## riders are. `drawn` turns metres along the route into where that is drawn.
func stand(s: float, me: RiderField.Ride, drawn: Callable) -> void:
	var ride: RiderField.Ride = field.riders.get("car")
	if ride == null:
		visible = false
		return
	var rear := s + ride.along - me.along if me else ride.along
	var ahead := ride.along - me.along if me else 0.0
	var size := 1.0 - smoothstep(SHRINKS_FROM, SHRINKS_TO, ahead)
	# A road that is ridden once ends: who is past its end is out of sight.
	if size <= 0.0 or (not _route.loop and rear > _route.length - 1.0):
		visible = false
		return
	visible = true
	var at := fposmod(rear, _route.length) if _route.loop else maxf(rear, 0.0)
	transform = placed(_route, float(drawn.call(at)) + RIDER_NOSE, _aside)
	if size < 1.0:
		transform.basis = transform.basis.scaled_local(Vector3.ONE * size)


## Where the car stands whose rear bumper is at `s`: its axles on the road, so
## that heading and pitch are the road's between them.
func placed(route: Route, s: float, aside: float) -> Transform3D:
	var half := length / 2.0
	var at := func(z: float) -> Vector3:
		var along := s + half - z
		return route.point(along) + route.right(along) * aside
	var back: Vector3 = at.call(axles[1])
	var front: Vector3 = at.call(axles[0])
	var basis := Basis.looking_at(front - back, Vector3.UP)
	# The line through the axles' road points, at LIFT over it.
	var origin := back - basis * Vector3(0, 0, axles[1]) + basis.y * LIFT
	return Transform3D(basis, origin)


## Its triangles and draw calls.
func cost() -> Dictionary:
	var out := {"draws": 0, "triangles": 0}
	for node: Node in find_children("*", "MeshInstance3D", true, false):
		var mesh: Mesh = (node as MeshInstance3D).mesh
		for k in mesh.get_surface_count():
			out.draws += 1
			out.triangles += (mesh.surface_get_arrays(k)[Mesh.ARRAY_INDEX] as PackedInt32Array).size() / 3
	return out


func _make() -> void:
	for child in get_children():
		remove_child(child)
		child.free()
	_axle_nodes = []
	kind = str(_style.get("kind", "estate"))
	if kind not in KINDS:
		push_error("no lead car called %s" % kind)
		kind = "estate"
	var made := Model.new(kind, _style.get("paint", Color("#b8402e")), _style.get("roof", Color("#f0e2bc")))
	made.fit(length)
	wheel_radius = made.radius
	sign_box = made.sign_box
	axles = [made.wheels[0], made.wheels[1]]
	var linear: bool = _style.get("linear", false)
	_add("Body", made.mesh_kit(made.body, linear), _materials[0])
	_add("Sign", made.mesh_kit(made.lit, false), _materials[1])
	var half_wide := WIDE / 2.0 + 0.12
	var half_long := length / 2.0 - 0.02
	var shadow := MeshKit.new()
	var outline: Array[Vector3] = []
	for p: Array in [[-1.0, -0.9], [-0.8, -1.0], [0.8, -1.0], [1.0, -0.9], [1.0, 0.9], [0.8, 1.0], [-0.8, 1.0], [-1.0, 0.9]]:
		outline.append(Vector3(p[0] * half_wide, -0.005, p[1] * half_long))
	for i in range(1, outline.size() - 1):
		shadow.tri("s", outline[0], outline[i], outline[i + 1], Color.WHITE)
	_add("Shadow", shadow, _materials[2])
	for i in 2:
		var wheels := MeshKit.new()
		for side: float in [-1.0, 1.0]:
			_wheel(wheels, side * (WIDE / 2.0 - 0.04), side, wheel_radius, linear)
		var axle := _add("FrontWheels" if i == 0 else "RearWheels", wheels, _materials[0])
		axle.position = Vector3(0, wheel_radius, axles[i])
		_axle_nodes.append(axle)


func _add(node_name: String, kit: MeshKit, material: Material) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	node.name = node_name
	node.mesh = kit.build(func(_n: String) -> Material: return material)
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(node)
	return node


## A wheel on its axle at x, its hub with a bar across, by which it is seen to turn.
func _wheel(kit: MeshKit, x: float, side: float, r: float, linear: bool) -> void:
	var sides := 12
	var wide := 0.24
	var tyre := TYRE.srgb_to_linear() if linear else TYRE
	var hub := HUB.srgb_to_linear() if linear else HUB
	var at := Vector3(x, 0, 0)
	var across := Vector3(wide / 2.0, 0, 0)
	for k in sides:
		var p := Vector3(0, sin(TAU * k / sides), cos(TAU * k / sides)) * r
		var q := Vector3(0, sin(TAU * (k + 1) / sides), cos(TAU * (k + 1) / sides)) * r
		var mid := (p + q) / 2.0
		Model.facing(kit, "w", at - across + p, at + across + p, at + across + q, tyre, at + mid * 2.0)
		Model.facing(kit, "w", at - across + p, at + across + q, at - across + q, tyre, at + mid * 2.0)
		for s: float in [-1.0, 1.0]:
			Model.facing(kit, "w", at + across * s, at + across * s + p, at + across * s + q, tyre, at + across * s * 3.0)
		var out := at + across * side * 1.04
		Model.facing(kit, "w", out, out + p * 0.55, out + q * 0.55, hub, out + across * side)
	var cap := at + across * side * 1.08
	for bar: Vector3 in [Vector3(0, 1, 0), Vector3(0, 0, 1)]:
		var long := bar * r * 0.52
		var thin := Vector3(0, bar.z, bar.y) * r * 0.08
		var dark := TRIM.srgb_to_linear() if linear else TRIM
		Model.facing(kit, "w", cap - long - thin, cap + long - thin, cap + long + thin, dark, cap + across * side)
		Model.facing(kit, "w", cap - long - thin, cap + long + thin, cap - long + thin, dark, cap + across * side)


## A car's shape in triangles: the body in the world's paint, and what is lit by
## itself (the sign's letters and the lamps). Designed at its own length, nose to
## -z, and then stretched to the length the application says (`fit`).
class Model:
	var body: Array = []  ## [a, b, c, colour]
	var lit: Array = []
	var radius := 0.31
	var sign_box: AABB
	var wheels: Array[float] = [-1.4, 1.4]  ## the axles' z, front first

	func _init(kind: String, paint: Color, roof: Color) -> void:
		var half := 2.0  # to the rear bumper
		var top := 1.5  # the roof
		var sign_z := 1.4
		var w := LeadCar.WIDE
		var trim := LeadCar.TRIM
		match kind:
			"estate", "woodie":
				prism([Vector2(-2.0, 0.34), Vector2(-2.0, 0.72), Vector2(-1.8, 0.86), Vector2(2.0, 0.92), Vector2(2.05, 0.34)], w, paint)
				cabin(0.89, 1.46, -0.9, 1.98, -0.45, 1.86, w - 0.04, w - 0.28, paint, roof, 3)
				top = 1.46
				half = 2.05
				sign_z = 1.55
				if kind == "woodie":
					for x: float in [-w / 2.0 - 0.01, w / 2.0 + 0.01]:
						box(Vector3(x, 0.66, 0.85), Vector3(0.02, 0.34, 2.0), LeadCar.WOOD)
					box(Vector3(0, 0.66, 2.05), Vector3(1.4, 0.3, 0.02), LeadCar.WOOD)
					for x: float in [-0.25, 0.25]:
						box(Vector3(x, 0.66, 2.065), Vector3(0.05, 0.3, 0.02), LeadCar.WOOD_LIGHT)
			"pickup":
				radius = 0.36
				prism([Vector2(-2.1, 0.45), Vector2(-2.1, 0.88), Vector2(-1.9, 1.02), Vector2(0.55, 1.04), Vector2(0.55, 0.45)], w + 0.06, paint)
				cabin(1.02, 1.72, -1.05, 0.55, -0.75, 0.45, w, w - 0.24, paint, roof, 2)
				box(Vector3(0, 0.58, 1.35), Vector3(w, 0.2, 1.6), paint.darkened(0.25))
				for x: float in [-w / 2.0, w / 2.0]:
					box(Vector3(x, 0.85, 1.35), Vector3(0.09, 0.4, 1.6), paint)
					box(Vector3(x, 1.07, 1.35), Vector3(0.11, 0.05, 1.62), roof)
				box(Vector3(0, 0.85, 2.11), Vector3(w + 0.09, 0.4, 0.08), paint)
				box(Vector3(0, 0.9, 2.16), Vector3(0.8, 0.07, 0.02), roof)
				# Spare wheels and a roll bar in the bed.
				for x: float in [-0.36, 0.36]:
					disc(Vector3(x, 1.12, 1.45), Vector3.RIGHT, 0.3, 0.14, LeadCar.TYRE, roof)
				for x: float in [-0.7, 0.7]:
					rod(Vector3(x, 0.9, 0.85), Vector3(x * 0.92, 1.72, 0.7), 0.04, trim)
				rod(Vector3(-0.65, 1.72, 0.7), Vector3(0.65, 1.72, 0.7), 0.04, trim)
				top = 1.72
				half = 2.15
				sign_z = 0.33
			"rally":
				prism([Vector2(-1.8, 0.32), Vector2(-1.8, 0.68), Vector2(-1.55, 0.84), Vector2(1.7, 0.94), Vector2(1.76, 0.32)], w + 0.04, paint)
				cabin(0.92, 1.45, -0.75, 1.68, -0.3, 1.25, w - 0.02, w - 0.34, paint, roof, 2)
				for x: float in [-0.3, 0.3]:
					box(Vector3(x, 0.66, 1.77), Vector3(0.2, 0.55, 0.012), roof)
					box(Vector3(x, 1.458, 0.45), Vector3(0.2, 0.012, 1.5), paint)
				for x: float in [-0.62, 0.62]:
					box(Vector3(x, 0.3, 1.6), Vector3(0.24, 0.3, 0.04), roof)
				half = 1.76
				top = 1.45
				sign_z = 1.0
			"van":
				prism([Vector2(-1.9, 0.34), Vector2(-1.9, 0.85), Vector2(-1.55, 1.05), Vector2(1.85, 1.08), Vector2(1.9, 0.34)], w, paint)
				cabin(1.05, 1.9, -1.45, 1.84, -1.0, 1.72, w - 0.02, w - 0.2, paint, roof, 2)
				box(Vector3(0, 0.72, 1.91), Vector3(1.5, 0.14, 0.02), roof)
				box(Vector3(0, 0.72, 0), Vector3(w + 0.02, 0.14, 3.7), roof)
				top = 1.9
				half = 1.9
				sign_z = 1.5
			"bus":
				prism([Vector2(-1.95, 0.36), Vector2(-2.0, 1.0), Vector2(-1.85, 1.14), Vector2(1.95, 1.14), Vector2(2.0, 0.36)], w, paint)
				cabin(1.12, 1.98, -1.85, 1.95, -1.55, 1.82, w - 0.02, w - 0.22, roof, roof, 3)
				box(Vector3(0, 0.78, 2.01), Vector3(0.6, 0.3, 0.02), roof)
				top = 1.98
				half = 2.0
				sign_z = 1.6
			"offroad":
				radius = 0.36
				prism([Vector2(-1.9, 0.5), Vector2(-1.9, 1.06), Vector2(1.8, 1.08), Vector2(1.8, 0.5)], w + 0.04, paint)
				cabin(1.06, 1.82, -0.75, 1.78, -0.55, 1.72, w, w - 0.14, paint, roof, 2)
				# The spare on the door, seen face on.
				disc(Vector3(0.18, 0.92, 1.86), Vector3.BACK, 0.34, 0.14, LeadCar.TYRE, roof)
				top = 1.82
				half = 1.9
				sign_z = 1.5
			"saloon":
				prism([Vector2(-2.2, 0.34), Vector2(-2.2, 0.76), Vector2(-1.9, 0.86), Vector2(2.15, 0.9), Vector2(2.22, 0.34)], w + 0.06, paint)
				cabin(0.88, 1.43, -0.85, 1.4, -0.4, 0.95, w - 0.02, w - 0.36, paint, roof, 2)
				box(Vector3(0, 0.62, 2.23), Vector3(1.1, 0.06, 0.02), roof)
				top = 1.43
				half = 2.22
				sign_z = 0.75
			"round":
				prism([Vector2(-1.75, 0.36), Vector2(-1.7, 0.7), Vector2(-1.2, 0.95), Vector2(1.35, 0.98), Vector2(1.75, 0.7), Vector2(1.72, 0.36)], w - 0.08, paint)
				cabin(0.95, 1.4, -0.95, 1.45, -0.55, 1.15, w - 0.14, w - 0.38, paint, paint, 2)
				cabin(1.4, 1.64, -0.55, 1.15, -0.2, 0.75, w - 0.38, w - 0.75, roof, roof, 0)
				top = 1.64
				half = 1.75
				sign_z = 0.55
		var wz := half - 0.55
		wheels = [-wz, wz]
		for x: float in [-w / 2.0 + 0.04, w / 2.0 - 0.04]:
			for z: float in wheels:
				box(Vector3(x * 1.03, radius * 2.0 + 0.02, z), Vector3(0.11, 0.06, radius * 2.15), trim)
		box(Vector3(0, 0.44, half + 0.01), Vector3(w + 0.02, 0.13, 0.1), trim)
		box(Vector3(0, 0.6, half + 0.01), Vector3(0.46, 0.14, 0.02), LeadCar.PLATE)
		for x: float in [-w / 2.0 + 0.16, w / 2.0 - 0.16]:
			box(Vector3(x, 0.74, half), Vector3(0.22, 0.16, 0.06), LeadCar.TAIL, true)
			box(Vector3(x, 0.62, half), Vector3(0.22, 0.07, 0.06), LeadCar.BLINK, true)
		for x: float in [-w / 2.0 - 0.1, w / 2.0 + 0.1]:
			box(Vector3(x, 1.2 if kind == "pickup" else 1.08, -0.85), Vector3(0.16, 0.12, 0.08), paint)
		_sign(top, sign_z)

	## The roof sign and its word, on both faces.
	func _sign(top: float, z: float) -> void:
		var y := top + 0.2
		sign_box = AABB(Vector3(-0.49, y - 0.155, z - 0.06), Vector3(0.98, 0.31, 0.12))
		box(Vector3(0, top + 0.035, z), Vector3(0.7, 0.07, 0.07), LeadCar.TRIM)
		box(Vector3(0, y, z), Vector3(0.98, 0.31, 0.09), LeadCar.SIGN_FRAME, true)
		var high := 0.2
		var gap := 0.22
		var wide := -gap
		for letter in "RACE":
			wide += float(LeadCar.GLYPHS[letter][0]) + gap
		wide *= high
		for face: float in [1.0, -1.0]:
			box(Vector3(0, y, z + face * 0.047), Vector3(0.92, 0.25, 0.006), LeadCar.SIGN_DARK, true)
			var x := -wide / 2.0
			var depth := z + face * 0.054
			for letter in "RACE":
				var glyph: Array = LeadCar.GLYPHS[letter]
				for outline: Array in glyph[1]:
					var p: Array[Vector3] = []
					for q: Array in outline:
						p.append(Vector3(face * (x + q[0] * high), y - high / 2.0 + q[1] * high, depth))
					for i in range(1, p.size() - 1):
						lit.append([p[0], p[i], p[i + 1], LeadCar.SIGN_INK, Vector3(0, y, z)])
				x += (float(glyph[0]) + gap) * high

	## Stretches the design along the road so that it is `long` from its front to
	## its rear, the middle at 0.
	func fit(long: float) -> void:
		var least := INF
		var most := -INF
		for list: Array in [body, lit]:
			for t: Array in list:
				for i in 3:
					least = minf(least, t[i].z)
					most = maxf(most, t[i].z)
		var k := long / (most - least)
		var mid := (most + least) / 2.0
		for list: Array in [body, lit]:
			for t: Array in list:
				for i in [0, 1, 2, 4]:
					t[i] = Vector3(t[i].x, t[i].y, (t[i].z - mid) * k)
		for i in 2:
			wheels[i] = (wheels[i] - mid) * k
		sign_box.position.z = (sign_box.position.z - mid) * k
		sign_box.size.z *= k

	func mesh_kit(list: Array, linear: bool) -> MeshKit:
		var kit := MeshKit.new()
		for t: Array in list:
			var colour: Color = t[3]
			if linear:
				colour = colour.srgb_to_linear()
			# Faces away from `inside`.
			var centre: Vector3 = (t[0] + t[1] + t[2]) / 3.0
			facing(kit, "c", t[0], t[1], t[2], colour, centre * 2.0 - t[4])
		return kit

	## A triangle seen from the side `toward` is on.
	static func facing(kit: MeshKit, mat: String, a: Vector3, b: Vector3, c: Vector3, col: Color, toward: Vector3) -> void:
		# MeshKit's front is where (c - a) x (b - a) points.
		if (c - a).cross(b - a).dot(toward - (a + b + c) / 3.0) >= 0.0:
			kit.tri(mat, a, b, c, col)
		else:
			kit.tri(mat, a, c, b, col)

	func tri(a: Vector3, b: Vector3, c: Vector3, col: Color, inside: Vector3, is_lit := false) -> void:
		(lit if is_lit else body).append([a, b, c, col, inside])

	func quad(a: Vector3, b: Vector3, c: Vector3, d: Vector3, col: Color, inside: Vector3, is_lit := false) -> void:
		tri(a, b, c, col, inside, is_lit)
		tri(a, c, d, col, inside, is_lit)

	func box(centre: Vector3, ext: Vector3, col: Color, is_lit := false, basis := Basis.IDENTITY) -> void:
		var p: Array[Vector3] = []
		for k in 8:
			var o := Vector3(ext.x if k & 1 else -ext.x, ext.y if k & 2 else -ext.y, ext.z if k & 4 else -ext.z)
			p.append(centre + basis * (o * 0.5))
		for f: Array in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5], [2, 3, 7, 6], [0, 1, 5, 4]]:
			quad(p[f[0]], p[f[1]], p[f[2]], p[f[3]], col, centre, is_lit)

	## A side outline (z, y), extruded across `width`.
	func prism(outline: Array, width: float, col: Color) -> void:
		var poly := PackedVector2Array(outline)
		var w := width * 0.5
		var turn := 1.0 if Geometry2D.is_polygon_clockwise(poly) else -1.0
		var ids := Geometry2D.triangulate_polygon(poly)
		for side: float in [-w, w]:
			for i in range(0, ids.size(), 3):
				var t: Array[Vector3] = []
				for k in 3:
					t.append(Vector3(side, poly[ids[i + k]].y, poly[ids[i + k]].x))
				tri(t[0], t[1], t[2], col, (t[0] + t[1] + t[2]) / 3.0 - Vector3(signf(side), 0, 0))
		for i in poly.size():
			var a := poly[i]
			var b := poly[(i + 1) % poly.size()]
			var edge := (b - a).normalized()
			var out := Vector2(-edge.y, edge.x) * turn
			var mid := (a + b) / 2.0 - out
			quad(Vector3(-w, a.y, a.x), Vector3(w, a.y, a.x), Vector3(w, b.y, b.x), Vector3(-w, b.y, b.x), col,
				Vector3(0, mid.y, mid.x))

	## A cabin: its foot z0..z1 at y0, its roof z2..z3 at y1, narrower above; glass
	## on all four sides, in `panes` along each flank (0: none at all).
	func cabin(y0: float, y1: float, z0: float, z1: float, z2: float, z3: float, w0: float, w1: float,
			paint: Color, roof: Color, panes := 1) -> void:
		var b := [Vector3(-w0 / 2, y0, z0), Vector3(w0 / 2, y0, z0), Vector3(w0 / 2, y0, z1), Vector3(-w0 / 2, y0, z1)]
		var t := [Vector3(-w1 / 2, y1, z2), Vector3(w1 / 2, y1, z2), Vector3(w1 / 2, y1, z3), Vector3(-w1 / 2, y1, z3)]
		var inside := Vector3(0, (y0 + y1) / 2, (z0 + z1) / 2)
		quad(t[0], t[1], t[2], t[3], roof, inside)
		for f: Array in [[0, 1], [1, 2], [2, 3], [3, 0]]:
			var q := [b[f[0]], b[f[1]], t[f[1]], t[f[0]]]
			quad(q[0], q[1], q[2], q[3], paint, inside)
			if panes == 0:
				continue
			var out: Vector3 = ((q[1] - q[0]) as Vector3).cross(q[3] - q[0]).normalized()
			if out.dot((q[0] + q[2]) / 2.0 - inside) < 0:
				out = -out
			var count: int = panes if f[0] == 1 or f[0] == 3 else 1
			for k in count:
				var u0 := float(k) / count + 0.07 / count + 0.02
				var u1 := float(k + 1) / count - 0.07 / count - 0.02
				var at := func(u: float, v: float, lift: float) -> Vector3:
					return (q[0] as Vector3).lerp(q[1], u).lerp((q[3] as Vector3).lerp(q[2], u), v) + out * lift
				quad(at.call(u0, 0.14, 0.012), at.call(u1, 0.14, 0.012), at.call(u1, 0.84, 0.012), at.call(u0, 0.84, 0.012),
					LeadCar.GLASS, inside)
				quad(at.call(u0 + 0.05 / count, 0.55, 0.018), at.call(u0 + 0.22 / count, 0.55, 0.018),
					at.call(u0 + 0.34 / count, 0.8, 0.018), at.call(u0 + 0.17 / count, 0.8, 0.018), LeadCar.GLINT, inside)

	## A spare wheel: a disc of radius `r`, `thick` along `axis`, its hub of
	## another colour.
	func disc(at: Vector3, axis: Vector3, r: float, thick: float, tyre: Color, hub: Color) -> void:
		var u := axis.cross(Vector3.UP).normalized()
		var v := Vector3.UP
		var half := axis * thick / 2.0
		for k in 12:
			var p := (u * cos(TAU * k / 12.0) + v * sin(TAU * k / 12.0)) * r
			var q := (u * cos(TAU * (k + 1) / 12.0) + v * sin(TAU * (k + 1) / 12.0)) * r
			quad(at - half + p, at + half + p, at + half + q, at - half + q, tyre, at)
			for s: float in [-1.0, 1.0]:
				tri(at + half * s, at + half * s + p, at + half * s + q, tyre, at)
				tri(at + half * s * 1.08, at + half * s * 1.08 + p * 0.5, at + half * s * 1.08 + q * 0.5, hub, at)

	func rod(a: Vector3, b: Vector3, r: float, col: Color) -> void:
		var d := (b - a).normalized()
		var basis := Basis.looking_at(d, Vector3.UP if absf(d.y) < 0.99 else Vector3.RIGHT)
		box((a + b) / 2.0, Vector3(r * 2.0, r * 2.0, a.distance_to(b)), col, false, basis)
