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
	_stand(parent, land, mat, kit, v[0] + 230.0, 1.0, 17.0, 2.7)
	var mills: Array = marks.windmills
	for i in 3:
		_stand(parent, land, mat, _windmill(), lerpf(mills[0], mills[1], [0.24, 0.5, 0.83][i]),
			[1.0, -1.0, 1.0][i], [26.0, 34.0, 24.0][i], 1.9)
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
			# Gaps between the houses show the fields; a wide one is the square.
			if rng.randf() < 0.82 and not (i >= 16 and i < 20):
				var kit := MeshKit.new()
				var h := rng.randf_range(3.6, 5.6)
				var w := rng.randf_range(7.0, 11.0)
				var d := rng.randf_range(5.0, 6.5)
				Kit.house(kit, Vector3.ZERO, 0.0, w, d, h, Color(WALLS[i % 4]), Color(ROOFS[(i * 2) % 3]), WINDOW)
				_dress(kit, w, d, h, Color(ROOFS[(i + 1) % 3]), rng)
				kit.box(Kit.S, Vector3(2.0, h + 3.0, 0), Vector3(0.6, 1.8, 0.6), Color("#7a4652"))
				_stand(parent, land, mat, kit, s + rng.randf_range(-3.0, 3.0), side, rng.randf_range(8.0, 13.0), 1.0)
				i += 1
			elif i >= 16 and i < 20:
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
		pane.call(-d * 0.5, d * 0.5, h - 0.22, h, Color("#6d3f50"))
	# Along the front: a plinth, a string course, pale stones at the corners,
	# and a window or two with a lamp already lit.
	var z := d * 0.5 + 0.07
	for f: float in [-1.0, 1.0]:
		var strip := func(x0: float, x1: float, y0: float, y1: float, col: Color) -> void:
			Kit.panel(kit, Vector3(x0, y0, z * f), Vector3(x1, y0, z * f), Vector3(x1, y1, z * f), Vector3(x0, y1, z * f),
				Vector3(0, 0, f), col)
		strip.call(-w * 0.5, w * 0.5, -0.2, 0.55, Color("#8f5f66"))
		strip.call(-w * 0.5, w * 0.5, h - 0.45, h - 0.2, Color("#6d3f50"))
		for k in int(h / 0.7):
			for x: float in [-w * 0.5, w * 0.5 - 0.5]:
				strip.call(x + (0.0 if k % 2 == 0 else 0.1), x + 0.5 - (0.0 if k % 2 == 0 else 0.1), 0.6 + k * 0.7,
					1.05 + k * 0.7, Color("#fbe3b0"))
		var count := maxi(int(w / 2.6), 2)
		for i in count:
			var x := (i + 0.5) * w / count - w * 0.5
			if i == count / 2:
				strip.call(x - 0.55, x + 0.55, 0.0, h * 0.5, Color("#5a3448"))
				continue
			strip.call(x - 0.42, x + 0.42, h * 0.34, h * 0.74, Color("#ffd878") if rng.randf() < 0.35 else WINDOW)
			strip.call(x - 0.8, x - 0.48, h * 0.34, h * 0.74, shutter)
			strip.call(x + 0.48, x + 0.8, h * 0.34, h * 0.74, shutter)


## A round stone tower with a dark turning cap, a gallery round it, and four
## lattice sails set square to the road.
static func _windmill() -> MeshKit:
	var kit := MeshKit.new()
	var n := 16
	var rings := [[0.0, 4.2], [3.0, 3.5], [8.0, 2.9], [11.5, 2.6]]
	for r in rings.size() - 1:
		for i in n:
			var a := TAU * i / n
			var b := TAU * (i + 1) / n
			var at := func(angle: float, ring: Array) -> Vector3:
				return Vector3(cos(angle) * ring[1], ring[0], sin(angle) * ring[1])
			Kit.panel(kit, at.call(a, rings[r]), at.call(b, rings[r]), at.call(b, rings[r + 1]), at.call(a, rings[r + 1]),
				Vector3(cos((a + b) * 0.5), 0, sin((a + b) * 0.5)), Color("#f1cf8e") if r > 0 else Color("#a9707a"))
	for i in n:
		var a := TAU * i / n
		var b := TAU * (i + 1) / n
		var p := Vector3(cos(a), 0, sin(a))
		var q := Vector3(cos(b), 0, sin(b))
		Kit.panel(kit, p * 4.3 + Vector3(0, 3.0, 0), q * 4.3 + Vector3(0, 3.0, 0), q * 4.3 + Vector3(0, 3.5, 0),
			p * 4.3 + Vector3(0, 3.5, 0), p + q, Color("#4a3040"))
		Kit.panel(kit, p * 3.3 + Vector3(0, 3.0, 0), q * 3.3 + Vector3(0, 3.0, 0), q * 4.3 + Vector3(0, 3.0, 0),
			p * 4.3 + Vector3(0, 3.0, 0), Vector3.DOWN, Color("#4a3040"))
	Kit.cone(kit, Vector3(0, 11.3, 0), 3.2, 4.6, n, Color("#6d3346"))
	Kit.cone(kit, Vector3(0, 15.4, 0), 0.35, 1.6, 6, Color("#f1cf8e"))
	var hub := Vector3(0, 11.8, 3.7)
	var wood := Color("#4a2f3c")
	var cloth := Color("#fbe7bc")
	for k in 4:
		var a := 0.5 + TAU * k / 4.0
		var out := Vector3(cos(a), sin(a), 0)
		var across := Vector3(-sin(a), cos(a), 0)
		var strip := func(r0: float, r1: float, w0: float, w1: float, col: Color, lift: float) -> void:
			var up := Vector3(0, 0, lift)
			Kit.panel(kit, hub + up + out * r0 + across * w0, hub + up + out * r1 + across * w0,
				hub + up + out * r1 + across * w1, hub + up + out * r0 + across * w1, Vector3.BACK, col)
		strip.call(0.0, 11.6, -0.22, 0.22, wood, 0.1)
		strip.call(2.2, 11.4, 0.2, 2.7, cloth, 0.0)
		strip.call(2.2, 11.4, 2.55, 2.8, wood, 0.05)
		for j in 6:
			var r := 2.2 + j * 1.8
			strip.call(r, r + 0.22, 0.2, 2.7, wood, 0.05)
	kit.box(Kit.S, hub, Vector3(1.0, 1.0, 1.0), wood)
	for y: float in [1.3, 5.5, 8.6]:
		kit.box(Kit.S, Vector3(0, y, 4.0 - y * 0.14), Vector3(1.0, 1.8 if y < 2.0 else 1.3, 0.5), WINDOW)
	return kit
