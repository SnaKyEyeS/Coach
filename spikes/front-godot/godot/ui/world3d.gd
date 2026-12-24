extends Node3D
## A plain moving world: a looping road over rolling ground, trees, fog, sun.

const RADIUS := 220.0
const TREES := 700

var speed := 8.0
var _s := 0.0
var _camera := Camera3D.new()
var _noise := FastNoiseLite.new()


func _road(s: float) -> Vector2:
	var a := s / RADIUS
	var r := RADIUS + 35.0 * sin(3.0 * a) + 14.0 * sin(7.0 * a + 1.0)
	return Vector2(cos(a), sin(a)) * r


func _road_distance(p: Vector2) -> float:
	var a := atan2(p.y, p.x)
	var r := RADIUS + 35.0 * sin(3.0 * a) + 14.0 * sin(7.0 * a + 1.0)
	return absf(p.length() - r)


func _height(p: Vector2) -> float:
	var base := _noise.get_noise_2d(p.x, p.y) * 7.0
	var away := smoothstep(6.0, 60.0, _road_distance(p))
	return base + away * (_noise.get_noise_2d(p.y * 2.3, p.x * 2.3) * 22.0 + 4.0)


func _material(colour: Color) -> StandardMaterial3D:
	var m := StandardMaterial3D.new()
	m.albedo_color = colour
	m.roughness = 1.0
	m.cull_mode = BaseMaterial3D.CULL_DISABLED
	return m


func _ready() -> void:
	_noise.frequency = 0.008
	_noise.seed = 7
	_terrain()
	_road_mesh()
	_trees()
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-38, 35, 0)
	sun.light_energy = 1.2
	sun.shadow_enabled = true
	sun.directional_shadow_max_distance = 110.0
	add_child(sun)
	var e := Environment.new()
	e.background_mode = Environment.BG_COLOR
	e.background_color = Color("a9c3cf")
	e.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	e.ambient_light_color = Color("9fb4c4")
	e.ambient_light_energy = 0.6
	e.fog_enabled = true
	e.fog_light_color = Color("a9c3cf")
	e.fog_density = 0.004
	var we := WorldEnvironment.new()
	we.environment = e
	add_child(we)
	_camera.fov = 62.0
	add_child(_camera)
	_camera.make_current()
	_move(0.0)


func _terrain() -> void:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var n := 160
	var half := 340.0
	var cell := 2.0 * half / n
	for z in n + 1:
		for x in n + 1:
			var p := Vector2(x * cell - half, z * cell - half)
			var g := 0.5 + 0.5 * _noise.get_noise_2d(p.x * 6.0, p.y * 6.0)
			st.set_color(Color("41593a").lerp(Color("7a8a4a"), g))
			st.add_vertex(Vector3(p.x, _height(p), p.y))
	for z in n:
		for x in n:
			var i := z * (n + 1) + x
			for k in [i, i + 1, i + n + 1, i + 1, i + n + 2, i + n + 1]:
				st.add_index(k)
	st.generate_normals()
	var mesh := MeshInstance3D.new()
	mesh.mesh = st.commit()
	var m := _material(Color.WHITE)
	m.vertex_color_use_as_albedo = true
	mesh.material_override = m
	add_child(mesh)


func _road_mesh() -> void:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var length := TAU * RADIUS
	var n := 700
	for i in n + 1:
		var s := length * i / n
		var p := _road(s)
		var side := (_road(s + 1.0) - p).normalized().orthogonal() * 2.6
		for q in [p - side, p + side]:
			st.set_normal(Vector3.UP)
			st.add_vertex(Vector3(q.x, _height(p) + 0.6, q.y))
	for i in n:
		var a := i * 2
		for k in [a, a + 2, a + 1, a + 1, a + 2, a + 3]:
			st.add_index(k)
	var mesh := MeshInstance3D.new()
	mesh.mesh = st.commit()
	mesh.material_override = _material(Color("55565a"))
	add_child(mesh)


func _trees() -> void:
	var trunk := CylinderMesh.new()
	trunk.top_radius = 0.18
	trunk.bottom_radius = 0.28
	trunk.height = 2.2
	trunk.radial_segments = 6
	trunk.rings = 1
	trunk.material = _material(Color("5b4634"))
	var crown := SphereMesh.new()
	crown.radius = 1.9
	crown.height = 4.4
	crown.radial_segments = 9
	crown.rings = 5
	crown.material = _material(Color("2f5233"))
	var rng := RandomNumberGenerator.new()
	rng.seed = 3
	var places: Array[Transform3D] = []
	while places.size() < TREES:
		var s := rng.randf() * TAU * RADIUS
		var p := _road(s)
		var side := (_road(s + 1.0) - p).normalized().orthogonal()
		var q := p + side * rng.randf_range(6.0, 55.0) * (1.0 if rng.randf() < 0.5 else -1.0)
		if _road_distance(q) < 5.5:
			continue
		var size := rng.randf_range(0.7, 1.5)
		places.append(Transform3D(Basis.from_scale(Vector3.ONE * size), Vector3(q.x, _height(q), q.y)))
	for part in [[trunk, 1.1], [crown, 3.6]]:
		var mm := MultiMesh.new()
		mm.transform_format = MultiMesh.TRANSFORM_3D
		mm.mesh = part[0]
		mm.instance_count = places.size()
		for i in places.size():
			var t := places[i]
			mm.set_instance_transform(i, t.translated_local(Vector3(0, part[1], 0)))
		var node := MultiMeshInstance3D.new()
		node.multimesh = mm
		add_child(node)


func _move(delta: float) -> void:
	_s += speed * delta
	var p := _road(_s)
	var ahead := _road(_s + 14.0)
	_camera.look_at_from_position(Vector3(p.x, _height(p) + 2.6, p.y), Vector3(ahead.x, _height(ahead) + 1.6, ahead.y))


func _process(delta: float) -> void:
	_move(delta)
