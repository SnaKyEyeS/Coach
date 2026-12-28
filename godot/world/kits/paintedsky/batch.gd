extends RefCounted
## Built things gathered into as few draws as their places allow: one mesh for
## each square of the map and draw distance. Surfaces drawn by solid.gdshader
## or solid_planted.gdshader all become one surface of prop.gdshader, their
## colours moved into the vertices; other materials keep a surface of their own.
## It reads the MeshKits themselves: asking a mesh for its arrays back waits for
## the renderer, a frame or so each time.

var prop: ShaderMaterial  ## prop.gdshader, the world's so that the hour reaches it
var cell := 300.0
var material: Callable  ## World.part: a MeshKit's surface name to its material

## The pieces' origins lie far underground: foliage.gdshader shrinks what
## stands within a few metres of the eye, measured from the model's origin.
const SUNK := -500.0

var _groups := {}  # [square, range] -> {material -> arrays}


func _init(p_material: Callable, p_prop: ShaderMaterial, p_cell := 300.0) -> void:
	material = p_material
	prop = p_prop
	cell = p_cell


## `range_end` 0 draws at any distance.
func add(kit: MeshKit, at: Transform3D, range_end := 0.0) -> void:
	var square := Vector2i(floori(at.origin.x / cell), floori(at.origin.z / cell))
	var centre := Vector3((square.x + 0.5) * cell, SUNK, (square.y + 0.5) * cell)
	var key := [square, range_end]
	if not _groups.has(key):
		_groups[key] = {}
	_append(_groups[key], kit, Transform3D(at.basis, at.origin - centre))


## The same mesh in one piece, for a thing that moves by itself.
func single(kit: MeshKit) -> ArrayMesh:
	var group := {}
	_append(group, kit, Transform3D.IDENTITY)
	return _build(group)


func flush(parent: Node3D) -> void:
	for key: Array in _groups:
		var square: Vector2i = key[0]
		var mi := MeshInstance3D.new()
		mi.mesh = _build(_groups[key])
		mi.position = Vector3((square.x + 0.5) * cell, SUNK, (square.y + 0.5) * cell)
		if key[1] > 0.0:
			mi.visibility_range_end = key[1] + cell * 0.7
		mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		parent.add_child(mi)
	_groups.clear()


func _append(group: Dictionary, kit: MeshKit, at: Transform3D) -> void:
	var turn := Transform3D(at.basis.orthonormalized(), Vector3.ZERO)
	for surface: String in kit._surfaces:
		var mat := material.call(surface) as ShaderMaterial
		var a: Dictionary = kit._surfaces[surface]
		var solid := mat != null and mat.shader.resource_path.get_file().begins_with("solid")
		var key: Material = prop if solid else mat
		if not group.has(key):
			group[key] = {"v": PackedVector3Array(), "n": PackedVector3Array(), "c": PackedColorArray(),
				"u": PackedVector2Array(), "u2": PackedVector2Array(), "i": PackedInt32Array(),
				"0": PackedFloat32Array(), "1": PackedFloat32Array(), "2": PackedFloat32Array(), "3": PackedFloat32Array()}
		var g: Dictionary = group[key]
		var v: PackedVector3Array = a.v
		var first: int = g.v.size()
		g.v.append_array(at * v)
		g.n.append_array(turn * (a.n as PackedVector3Array))
		g.c.append_array(a.c)
		for k: int in a.i:
			g.i.append(first + k)
		if not solid:
			g.u.append_array(a.u)
			continue
		var uv := PackedVector2Array()
		var uv2 := PackedVector2Array()
		uv.resize(v.size())
		uv2.resize(v.size())
		for k in v.size():
			uv[k] = Vector2(v[k].x, v[k].y)
			uv2[k] = Vector2(v[k].z, 0.0)
		g.u.append_array(uv)
		g.u2.append_array(uv2)
		var colour := _colour(mat, "albedo", Color.WHITE)
		var shade := _colour(mat, "shade", Color(0.7, 0.72, 0.82))
		var other := _colour(mat, "patch_colour", Color.BLACK)
		var scale: Vector3 = _number(mat, "stroke_scale", Vector3(2.0, 0.6, 2.0))
		g["0"].append_array(_fill([colour.r, colour.g, colour.b, _number(mat, "strokes", 0.12)], v.size()))
		g["1"].append_array(_fill([scale.x, scale.y, scale.z, _number(mat, "courses", 0.0)], v.size()))
		g["2"].append_array(_fill([shade.r, shade.g, shade.b, _number(mat, "patches", 0.0)], v.size()))
		g["3"].append_array(_fill([other.r, other.g, other.b, 0.0], v.size()))


func _number(mat: ShaderMaterial, name: String, fallback: Variant) -> Variant:
	var v: Variant = mat.get_shader_parameter(name)
	return fallback if v == null else v


func _colour(mat: ShaderMaterial, name: String, fallback: Color) -> Color:
	return (_number(mat, name, fallback) as Color).srgb_to_linear()


func _fill(four: Array, n: int) -> PackedFloat32Array:
	var out := PackedFloat32Array(four)
	while out.size() < n * 4:
		out.append_array(out)
	out.resize(n * 4)
	return out


func _build(group: Dictionary) -> ArrayMesh:
	var mesh := ArrayMesh.new()
	for mat: Material in group:
		var g: Dictionary = group[mat]
		var arrays := []
		arrays.resize(Mesh.ARRAY_MAX)
		arrays[Mesh.ARRAY_VERTEX] = g.v
		arrays[Mesh.ARRAY_NORMAL] = g.n
		arrays[Mesh.ARRAY_COLOR] = g.c
		arrays[Mesh.ARRAY_TEX_UV] = g.u
		arrays[Mesh.ARRAY_INDEX] = g.i
		var flags := 0
		if mat == prop:
			arrays[Mesh.ARRAY_TEX_UV2] = g.u2
			var shifts := [Mesh.ARRAY_FORMAT_CUSTOM0_SHIFT, Mesh.ARRAY_FORMAT_CUSTOM1_SHIFT,
				Mesh.ARRAY_FORMAT_CUSTOM2_SHIFT, Mesh.ARRAY_FORMAT_CUSTOM3_SHIFT]
			for k in 4:
				arrays[Mesh.ARRAY_CUSTOM0 + k] = g[str(k)]
				flags |= Mesh.ARRAY_CUSTOM_RGBA_FLOAT << shifts[k]
		mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays, [], {}, flags)
		mesh.surface_set_material(mesh.get_surface_count() - 1, mat)
	return mesh

