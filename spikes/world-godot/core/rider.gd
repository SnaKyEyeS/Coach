class_name Rider
extends Node3D
## A road rider and bike, built from tubes. Local -z is forward, y up, the
## tyres touch y = 0. `advance` turns the wheels and the legs.

const WHEEL := 0.34
const CRANK := 0.17
const THIGH := 0.43
const SHIN := 0.44

var _wheels: Array[Node3D] = []
var _legs: Array = []  # per side: [thigh, shin, shoe, crank]
var _crank_angle := 0.0
var _mats: Dictionary = {}
var _world: World


## Parts are named frame, black, shorts, jersey, stripe, skin, helmet, shoe,
## rim and shadow (a flat quad under the bike); the world supplies a material
## for each.
func _init(world: World) -> void:
	_world = world


func _ready() -> void:
	var bb := Vector3(0, 0.29, 0.05)
	var rear := Vector3(0, WHEEL, 0.47)
	var front := Vector3(0, WHEEL, -0.55)
	var seat := Vector3(0, 0.86, 0.22)
	var head := Vector3(0, 0.80, -0.36)
	for hub: Vector3 in [rear, front]:
		_wheels.append(_wheel(hub))
	var frame := "frame"
	for t in [[bb, seat, 0.019], [bb, head, 0.022], [seat + Vector3(0, -0.05, 0), head + Vector3(0, 0.03, 0), 0.017],
			[bb, rear, 0.013], [seat, rear, 0.012], [head + Vector3(0, -0.02, 0), front, 0.015]]:
		_tube(t[0], t[1], t[2], frame)
	_tube(seat, seat + Vector3(0, 0.09, 0.03), 0.012, "black")
	_ball(seat + Vector3(0, 0.1, 0.04), Vector3(0.042, 0.016, 0.125), "black")
	var bar := head + Vector3(0, 0.08, -0.08)
	_tube(head, bar, 0.014, "black")
	_tube(bar + Vector3(-0.21, 0, 0), bar + Vector3(0.21, 0, 0), 0.013, "black")
	for x in [-0.21, 0.21]:
		_tube(bar + Vector3(x, 0, 0), bar + Vector3(x, -0.02, -0.11), 0.016, "black")
		_tube(bar + Vector3(x, -0.02, -0.11), bar + Vector3(x, -0.14, -0.05), 0.014, "black")

	var hip := Vector3(0, 0.96, 0.17)
	var chest := Vector3(0, 1.28, -0.14)
	var neck := Vector3(0, 1.38, -0.24)
	_tube(hip + Vector3(0, -0.02, 0.02), hip.lerp(chest, 0.3), 0.108, "shorts")
	_tapered(hip.lerp(chest, 0.22), hip.lerp(chest, 0.55), 0.112, 0.128, "jersey")
	_tapered(hip.lerp(chest, 0.55), chest, 0.128, 0.16, "jersey")
	_ball(chest, Vector3(0.175, 0.11, 0.13), "jersey")
	_tapered(hip.lerp(chest, 0.34), hip.lerp(chest, 0.44), 0.121, 0.126, "stripe")
	_tube(chest, neck, 0.05, "skin")
	_ball(neck + Vector3(0, 0.09, -0.05), Vector3(0.095, 0.11, 0.11), "skin")
	_ball(neck + Vector3(0, 0.14, -0.05), Vector3(0.112, 0.082, 0.15), "helmet")
	_ball(neck + Vector3(0, 0.12, 0.04), Vector3(0.07, 0.05, 0.11), "helmet")
	_tube(bb.lerp(head, 0.45) + Vector3(0, 0.07, 0), bb.lerp(head, 0.75) + Vector3(0, 0.07, 0), 0.037, "stripe")
	for x in [-1.0, 1.0]:
		var shoulder := chest + Vector3(0.19 * x, 0.0, -0.01)
		var elbow := Vector3(0.23 * x, 1.07, -0.33)
		var hand := bar + Vector3(0.21 * x, 0.02, -0.07)
		_tube(shoulder, shoulder.lerp(elbow, 0.55), 0.048, "jersey")
		_tube(shoulder.lerp(elbow, 0.5), elbow, 0.042, "skin")
		_tube(elbow, hand, 0.032, "skin")
		_ball(hand, Vector3(0.038, 0.035, 0.05), "black")
		_legs.append([_bone(0.074, "shorts"), _bone(0.046, "skin"), _bone(0.04, "shoe"), _bone(0.014, "black")])
	var ground := QuadMesh.new()
	ground.size = Vector2(1.0, 2.1)
	ground.orientation = PlaneMesh.FACE_Y
	_mesh(ground, "shadow").position = Vector3(0.12, 0.03, 0.0)
	advance(0.0, 0.0)


func advance(distance: float, delta: float) -> void:
	for w in _wheels:
		w.rotation.x -= distance / WHEEL
	# About 85 rpm while moving.
	if distance > 0.0:
		_crank_angle = fmod(_crank_angle + delta * TAU * 85.0 / 60.0, TAU)
	var bb := Vector3(0, 0.29, 0.05)
	for i in 2:
		var x := -1.0 if i == 0 else 1.0
		var a := _crank_angle + PI * i
		var pedal := bb + Vector3(0.14 * x, sin(a) * CRANK, -cos(a) * CRANK)
		var hip := Vector3(0.095 * x, 0.94, 0.16)
		var ankle := pedal + Vector3(0, 0.09, 0.05)
		var to := ankle - hip
		var len := minf(to.length(), THIGH + SHIN - 0.005)
		var dir := to.normalized()
		var along := (THIGH * THIGH - SHIN * SHIN + len * len) / (2.0 * len)
		var out := sqrt(maxf(THIGH * THIGH - along * along, 0.0))
		var bend := Vector3(0, 0, -1) - dir * dir.dot(Vector3(0, 0, -1))
		var knee := hip + dir * along + bend.normalized() * out
		_stretch(_legs[i][0], hip, knee)
		_stretch(_legs[i][1], knee, ankle)
		_stretch(_legs[i][2], ankle + Vector3(0, -0.04, 0.03), pedal + Vector3(0, 0.02, -0.08))
		_stretch(_legs[i][3], bb + Vector3(0.09 * x, 0, 0), pedal)


func _mat(name: String) -> Material:
	if not _mats.has(name):
		_mats[name] = _world.rider_material(name)
	return _mats[name]


func _mesh(mesh: Mesh, mat: String, parent: Node3D = self) -> MeshInstance3D:
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = _mat(mat)
	parent.add_child(mi)
	return mi


## A capsule of unit length that `_stretch` lays between two points.
func _bone(radius: float, mat: String) -> MeshInstance3D:
	var m := CylinderMesh.new()
	m.top_radius = radius * 0.72
	m.bottom_radius = radius
	m.height = 1.0
	m.radial_segments = 10
	m.rings = 0
	var bone := _mesh(m, mat)
	_ball(Vector3(0, -0.5, 0), Vector3(radius, radius / 0.45, radius), mat, bone)
	return bone


func _stretch(bone: MeshInstance3D, a: Vector3, b: Vector3) -> void:
	var y := b - a
	var x := y.cross(Vector3.FORWARD if absf(y.normalized().z) < 0.95 else Vector3.RIGHT).normalized()
	var z := x.cross(y.normalized())
	bone.transform = Transform3D(Basis(x, y, z), (a + b) * 0.5)


func _tube(a: Vector3, b: Vector3, radius: float, mat: String) -> void:
	var m := CapsuleMesh.new()
	m.radius = radius
	m.height = a.distance_to(b) + radius * 2.0
	m.radial_segments = 12
	m.rings = 3
	var mi := _mesh(m, mat)
	var y := (b - a).normalized()
	var x := y.cross(Vector3.FORWARD if absf(y.z) < 0.95 else Vector3.RIGHT).normalized()
	mi.transform = Transform3D(Basis(x, y, x.cross(y)), (a + b) * 0.5)


func _tapered(a: Vector3, b: Vector3, ra: float, rb: float, mat: String) -> void:
	var m := CylinderMesh.new()
	m.bottom_radius = ra
	m.top_radius = rb
	m.height = 1.0
	m.radial_segments = 16
	m.rings = 0
	_stretch(_mesh(m, mat), a, b)


func _ball(at: Vector3, radius: Vector3, mat: String, parent: Node3D = self) -> void:
	var m := SphereMesh.new()
	m.radius = 1.0
	m.height = 2.0
	m.radial_segments = 14
	m.rings = 8
	var mi := _mesh(m, mat, parent)
	mi.position = at
	mi.scale = radius


func _wheel(hub: Vector3) -> Node3D:
	var node := Node3D.new()
	node.position = hub
	add_child(node)
	for part in [[WHEEL - 0.028, WHEEL, "black"], [WHEEL - 0.062, WHEEL - 0.03, "rim"]]:
		var t := TorusMesh.new()
		t.inner_radius = part[0]
		t.outer_radius = part[1]
		t.rings = 40
		t.ring_segments = 8
		_mesh(t, part[2], node).rotation.z = PI / 2
	for i in 8:
		var a := PI * i / 8
		var s := CylinderMesh.new()
		s.top_radius = 0.0022
		s.bottom_radius = 0.0022
		s.height = (WHEEL - 0.04) * 2.0
		s.radial_segments = 4
		s.rings = 0
		_mesh(s, "rim", node).rotation.x = a
	return node
