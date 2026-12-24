extends RefCounted
## The village and its spire, the windmills, farms: what the rider knows the
## lap by.

const Kit := preload("../../kits/poster/kit.gd")

const WALLS := ["#f1cf8e", "#e8b27c", "#d9a08a", "#f3dcae"]
const ROOFS := ["#8a3a44", "#a04a44", "#6d3346"]
const WINDOW := Color("#3d2c46")


static func build(parent: Node3D, land: Landscape, mat: Material) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 31
	var route := land.route
	var marks := {}
	for e: Dictionary in route.data.scenery:
		marks[e.kind] = [e.from, minf(e.to, route.length)]
	_village(parent, land, mat, marks.village, rng)
	# The church beyond the village, and seen from the avenue against the sun.
	var v: Array = marks.village
	var kit := MeshKit.new()
	Kit.church(kit, Vector3.ZERO, 0.0, Color("#e8b88a"), Color("#8a3a44"), Color("#4a3550"), WINDOW)
	_stand(parent, land, mat, kit, v[0] + 230.0, 1.0, 22.0, 2.0)
	var mills: Array = marks.windmills
	for i in 3:
		_stand(parent, land, mat, _windmill(), lerpf(mills[0], mills[1], [0.24, 0.5, 0.83][i]),
			[1.0, -1.0, 1.0][i], [21.0, 30.0, 18.0][i], 1.5)
	var farm: Array = marks.farm
	for at: float in [0.3, 0.72]:
		var barn := MeshKit.new()
		Kit.house(barn, Vector3.ZERO, 0.0, 18.0, 9.0, 5.0, Color("#b8705a"), Color("#6d3346"), WINDOW)
		Kit.house(barn, Vector3(13.0, 0, -7.0), PI / 2, 9.0, 6.0, 3.6, Color("#f1cf8e"), Color("#8a3a44"), WINDOW)
		_stand(parent, land, mat, barn, lerpf(farm[0], farm[1], at), 1.0 if at < 0.5 else -1.0, 26.0, 1.0)
	# A few birds against the sun over the avenue.
	var bird := Kit.bird(Color("#2c2740")).build(func(_n: String) -> Material: return mat)
	var west := Vector3(-0.99, 0.0, 0.14)
	for i in 6:
		var mi := MeshInstance3D.new()
		mi.mesh = bird
		mi.position = route.point(300.0) + west * (620.0 + i * 25.0) + Vector3(0, 92.0 + [0, 14, 5, 25, 18, 31][i],
			[-80.0, -48.0, -22.0, 40.0, 66.0, 90.0][i])
		mi.scale = Vector3.ONE * 5.0
		parent.add_child(mi)
	# Far steeples, so that every heading has something to steer by.
	for e: Array in [[0.24, -1.0, 420.0], [0.47, 1.0, 520.0], [0.66, -1.0, 380.0], [0.93, 1.0, 450.0]]:
		var far := MeshKit.new()
		Kit.church(far, Vector3.ZERO, 0.0, Color("#d99a86"), Color("#8a3a54"), Color("#4a3550"), WINDOW)
		for i in 5:
			Kit.house(far, Vector3(rng.randf_range(-34.0, 34.0), 0, rng.randf_range(-20.0, 20.0)), rng.randf() * TAU, 9.0, 7.0,
				4.0, Color(WALLS[i % 4]), Color(ROOFS[i % 3]), WINDOW)
		_stand(parent, land, mat, far, route.length * e[0], e[1], e[2], 1.6)


## Puts what `kit` holds `d` metres to `side` of the road at `s`, facing it.
static func _stand(parent: Node3D, land: Landscape, mat: Material, kit: MeshKit, s: float, side: float, d: float,
		scale: float) -> void:
	var route := land.route
	var at := route.point(s) + route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.3
	var back := -route.right(s) * side
	var mi := MeshInstance3D.new()
	mi.mesh = kit.build(func(_n: String) -> Material: return mat)
	mi.position = at
	mi.rotation.y = atan2(back.x, back.z)
	mi.scale = Vector3.ONE * scale
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)


## Two rows of houses with their fronts to the road.
static func _village(parent: Node3D, land: Landscape, mat: Material, mark: Array, rng: RandomNumberGenerator) -> void:
	var s: float = mark[0] + 70.0
	var i := 0
	while s < mark[1] - 80.0:
		for side: float in [-1.0, 1.0]:
			if rng.randf() < 0.92:
				var kit := MeshKit.new()
				var h := rng.randf_range(3.6, 5.6)
				var w := rng.randf_range(7.0, 11.0)
				var d := rng.randf_range(5.0, 6.5)
				Kit.house(kit, Vector3.ZERO, 0.0, w, d, h, Color(WALLS[i % 4]), Color(ROOFS[(i * 2) % 3]), WINDOW)
				_dress(kit, w, d, h, Color(ROOFS[(i + 1) % 3]), rng)
				kit.box(Kit.S, Vector3(2.0, h + 3.0, 0), Vector3(0.6, 1.8, 0.6), Color("#7a4652"))
				_stand(parent, land, mat, kit, s + rng.randf_range(-3.0, 3.0), side, rng.randf_range(7.5, 10.0), 1.0)
				i += 1
		s += rng.randf_range(11.0, 15.0)


## What the rider sees of a house as he comes up the street: windows with
## painted shutters in the gable ends and on the front, a door.
static func _dress(kit: MeshKit, w: float, d: float, h: float, paint: Color, rng: RandomNumberGenerator) -> void:
	var shutter := paint if rng.randf() < 0.5 else Color("#3f5a5c")
	for f: float in [-1.0, 1.0]:
		var x := f * (w * 0.5 + 0.06)
		var pane := func(z0: float, z1: float, y0: float, y1: float, col: Color) -> void:
			Kit.panel(kit, Vector3(x, y0, z0), Vector3(x, y0, z1), Vector3(x, y1, z1), Vector3(x, y1, z0), Vector3(f, 0, 0), col)
		for at: float in [-d * 0.22, d * 0.22]:
			pane.call(at - 0.35, at + 0.35, h * 0.36, h * 0.72, WINDOW)
			pane.call(at - 0.7, at - 0.4, h * 0.36, h * 0.72, shutter)
			pane.call(at + 0.4, at + 0.7, h * 0.36, h * 0.72, shutter)
		pane.call(-0.28, 0.28, h + d * 0.1, h + d * 0.24, WINDOW)
		pane.call(-d * 0.5, d * 0.5, -0.2, 0.5, Color("#8f5f66"))


## A round tower under a pointed cap, four sails set square to the road.
static func _windmill() -> MeshKit:
	var kit := MeshKit.new()
	var n := 10
	for i in n:
		var a := TAU * i / n
		var b := TAU * (i + 1) / n
		var lo_a := Vector3(cos(a) * 3.6, 0, sin(a) * 3.6)
		var lo_b := Vector3(cos(b) * 3.6, 0, sin(b) * 3.6)
		var hi_a := Vector3(cos(a) * 2.5, 11.0, sin(a) * 2.5)
		var hi_b := Vector3(cos(b) * 2.5, 11.0, sin(b) * 2.5)
		Kit.panel(kit, lo_a, lo_b, hi_b, hi_a, (lo_a + lo_b) * 0.5, Color("#f1cf8e"))
	Kit.cone(kit, Vector3(0, 11.0, 0), 3.0, 4.2, n, Color("#8a3a44"))
	var hub := Vector3(0, 11.2, 3.3)
	for k in 4:
		var a := 0.5 + TAU * k / 4.0
		var out := Vector3(cos(a), sin(a), 0)
		var across := Vector3(-sin(a), cos(a), 0)
		Kit.panel(kit, hub + out * 1.2, hub + out * 11.0, hub + out * 11.0 + across * 2.2, hub + out * 2.4 + across * 2.2,
			Vector3.BACK, Color("#fbe7bc"))
		Kit.panel(kit, hub, hub + out * 11.2, hub + out * 11.2 - across * 0.3, hub - across * 0.3, Vector3.BACK,
			Color("#4a3040"))
	for y: float in [3.0, 6.5]:
		kit.box(Kit.S, Vector3(0, y, 3.45 - y * 0.09), Vector3(0.9, 1.4, 0.1), WINDOW)
	return kit
