extends RefCounted
## What the rider knows the lap by: lanterns, fallen giants across the road, a
## hut in the glade, a hollow tree with a lit door.

const Kit := preload("../../kits/patterned/kit.gd")

const STONE := Color("#5d7a72")
const BARK := Color("#1a3032")
const ROOF := Color("#97694e")
const GLOW := Color("#ffd77a")


static func build(parent: Node3D, land: Landscape, mat: Material) -> void:
	var route := land.route
	var marks := {}
	for e: Dictionary in route.data.scenery:
		marks[e.kind] = [e.from, minf(e.to, route.length)]
	var rng := RandomNumberGenerator.new()
	rng.seed = 91
	# Stone lanterns, lit, alternating sides.
	var lantern := MeshKit.new()
	Kit.box(lantern, Vector3(0, 0.6, 0), Vector3(0.34, 1.3, 0.34), STONE, Basis.IDENTITY, Kit.BEDDED)
	Kit.box(lantern, Vector3(0, 1.5, 0), Vector3(0.66, 0.56, 0.66), GLOW, Basis.IDENTITY, Kit.LIT)
	Kit.cone(lantern, Vector3(0, 1.78, 0), 0.68, 0.55, 4, ROOF, Kit.PLAIN, PI / 4)
	var lamp := lantern.build(func(_n: String) -> Material: return mat)
	var span: Array = marks.lanterns
	var s: float = span[0] + 10.0
	var side := 1.0
	while s < span[1]:
		_stand(parent, land, lamp, s, side, 2.9)
		side = -side
		s += 22.0
	# Fallen giants, resting across the road on their own broken limbs.
	var fallen: Array = marks.fallen
	var k := 0
	s = fallen[0] + 160.0
	while s < fallen[1] - 60.0:
		var kit := MeshKit.new()
		var log := MeshKit.new()
		Kit.trunk(log, 1.3, 22.0, 10, BARK, Kit.BARK, rng, 4)
		var mi := _stand(parent, land, log.build(func(_n: String) -> Material: return mat), s, -1.0, 9.0)
		mi.position.y = route.point(s).y + 5.6 + (k % 2) * 0.8
		mi.rotation = Vector3(0, mi.rotation.y, 0)
		# Lie it over: its length from this side to the other, a little askew.
		var across := route.right(s)
		var up := (across + Vector3(0, 0.05 if k % 2 == 0 else -0.04, 0) + route.forward(s) * 0.2 * (k % 3 - 1)).normalized()
		var x := up.cross(Vector3.UP).normalized()
		mi.basis = Basis(x, up, x.cross(up))
		for f: float in [-1.0, 1.0]:
			Kit.trunk(kit, 0.8, 5.6, 7, BARK, Kit.BARK, rng, 2)
			_stand(parent, land, kit.build(func(_n: String) -> Material: return mat), s, f, 6.5)
			kit = MeshKit.new()
		k += 1
		s += 240.0
	# The hut in the glade.
	var glade: Array = marks.glade
	var hut := MeshKit.new()
	Kit.house(hut, Vector3.ZERO, 0.0, 9.0, 6.0, 3.6, STONE, ROOF, GLOW)
	_stand(parent, land, hut.build(func(_n: String) -> Material: return mat), (glade[0] + glade[1]) * 0.5, 1.0, 17.0)
	# Hollow trees with lit doors, one at the head of each long stretch.
	for name: String in ["cathedral", "hollow", "boulders", "rise"]:
		var tree := MeshKit.new()
		Kit.trunk(tree, 2.6, 30.0, 14, BARK, Kit.BARK, rng)
		Kit.panel(tree, Vector3(-0.9, 0.0, 3.7), Vector3(0.9, 0.0, 3.7), Vector3(0.75, 2.4, 2.9), Vector3(-0.75, 2.4, 2.9),
			Vector3.BACK, GLOW, Kit.LIT)
		Kit.face(tree, Vector3(-0.75, 2.4, 2.9), Vector3(0.75, 2.4, 2.9), Vector3(0, 3.3, 2.75), Vector3.BACK, GLOW, Kit.LIT)
		Kit.panel(tree, Vector3(-0.3, 6.0, 2.62), Vector3(0.3, 6.0, 2.62), Vector3(0.3, 7.0, 2.6), Vector3(-0.3, 7.0, 2.6),
			Vector3.BACK, GLOW, Kit.LIT)
		_stand(parent, land, tree.build(func(_n: String) -> Material: return mat), marks[name][0] + 90.0, 1.0, 9.0)


## Puts `mesh` `d` metres to `side` of the road at `s`, its front to the road.
static func _stand(parent: Node3D, land: Landscape, mesh: Mesh, s: float, side: float, d: float) -> MeshInstance3D:
	var route := land.route
	var at := route.point(s) + route.right(s) * side * d
	at.y = land.height(at.x, at.z) - 0.2
	var back := -route.right(s) * side
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.position = at
	mi.rotation.y = atan2(back.x, back.z)
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)
	return mi
