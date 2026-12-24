class_name MeshKit
extends RefCounted
## Collects triangles by material name and turns them into one ArrayMesh.
## Vertex colour: rgb = shade, a = how much the vertex moves in the wind.

var _surfaces := {}


func _surface(mat: String) -> Dictionary:
	if not _surfaces.has(mat):
		_surfaces[mat] = {
			"v": PackedVector3Array(), "n": PackedVector3Array(),
			"c": PackedColorArray(), "u": PackedVector2Array(), "i": PackedInt32Array()}
	return _surfaces[mat]


func vertex(mat: String, p: Vector3, n: Vector3, c: Color, uv := Vector2.ZERO) -> int:
	var s := _surface(mat)
	s.v.append(p)
	s.n.append(n)
	s.c.append(c)
	s.u.append(uv)
	_surfaces[mat] = s
	return s.v.size() - 1


func index(mat: String, a: int, b: int, c: int) -> void:
	var s := _surface(mat)
	s.i.append(a)
	s.i.append(b)
	s.i.append(c)
	_surfaces[mat] = s


func tri(mat: String, a: Vector3, b: Vector3, c: Vector3, col: Color) -> void:
	var n := (c - a).cross(b - a).normalized()
	var i := vertex(mat, a, n, col)
	vertex(mat, b, n, col)
	vertex(mat, c, n, col)
	index(mat, i, i + 1, i + 2)


## a, b, c, d clockwise seen from the front.
func quad(mat: String, a: Vector3, b: Vector3, c: Vector3, d: Vector3, col: Color) -> void:
	tri(mat, a, b, c, col)
	tri(mat, a, c, d, col)


func box(mat: String, centre: Vector3, ext: Vector3, col: Color, basis := Basis.IDENTITY) -> void:
	var p: Array[Vector3] = []
	for k in 8:
		var o := Vector3(ext.x if k & 1 else -ext.x, ext.y if k & 2 else -ext.y, ext.z if k & 4 else -ext.z)
		p.append(centre + basis * (o * 0.5))
	quad(mat, p[0], p[1], p[3], p[2], col)
	quad(mat, p[5], p[4], p[6], p[7], col)
	quad(mat, p[4], p[0], p[2], p[6], col)
	quad(mat, p[1], p[5], p[7], p[3], col)
	quad(mat, p[2], p[3], p[7], p[6], col)
	quad(mat, p[4], p[5], p[1], p[0], col)


## Tapered tube from a to b, smooth shaded.
func tube(mat: String, a: Vector3, b: Vector3, ra: float, rb: float, sides: int,
		col: Color, sway_a := 0.0, sway_b := 0.0) -> void:
	var axis := (b - a).normalized()
	var u := axis.cross(Vector3.RIGHT if absf(axis.x) < 0.9 else Vector3.UP).normalized()
	var w := axis.cross(u)
	var first := _surface(mat).v.size() as int
	for k in sides + 1:
		var t := TAU * k / sides
		var n := u * cos(t) + w * sin(t)
		vertex(mat, a + n * ra, n, Color(col.r, col.g, col.b, sway_a), Vector2(float(k) / sides, 0))
		vertex(mat, b + n * rb, n, Color(col.r, col.g, col.b, sway_b), Vector2(float(k) / sides, 1))
	for k in sides:
		var i := first + k * 2
		index(mat, i, i + 1, i + 2)
		index(mat, i + 2, i + 1, i + 3)


const _ICO_V := [
	Vector3(-0.5257, 0.8507, 0), Vector3(0.5257, 0.8507, 0), Vector3(-0.5257, -0.8507, 0),
	Vector3(0.5257, -0.8507, 0), Vector3(0, -0.5257, 0.8507), Vector3(0, 0.5257, 0.8507),
	Vector3(0, -0.5257, -0.8507), Vector3(0, 0.5257, -0.8507), Vector3(0.8507, 0, -0.5257),
	Vector3(0.8507, 0, 0.5257), Vector3(-0.8507, 0, -0.5257), Vector3(-0.8507, 0, 0.5257)]
const _ICO_I := [
	0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6,
	7, 1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1]


## A lumpy ellipsoid: the foliage mass of the solid styles.
func blob(mat: String, centre: Vector3, radius: Vector3, detail: int, lump: float,
		rng: RandomNumberGenerator, shade_low := 0.62, sway := 0.0) -> void:
	var verts: Array = _ICO_V.duplicate()
	var faces: Array = _ICO_I.duplicate()
	for _d in detail:
		var mids := {}
		var next := []
		for f in range(0, faces.size(), 3):
			var m := []
			for e in 3:
				var a: int = faces[f + e]
				var b: int = faces[f + (e + 1) % 3]
				var key := Vector2i(mini(a, b), maxi(a, b))
				if not mids.has(key):
					mids[key] = verts.size()
					verts.append(((verts[a] + verts[b]) * 0.5).normalized())
				m.append(mids[key])
			next.append_array([faces[f], m[0], m[2], faces[f + 1], m[1], m[0],
				faces[f + 2], m[2], m[1], m[0], m[1], m[2]])
		faces = next
	var first := _surface(mat).v.size() as int
	for v: Vector3 in verts:
		var k := 1.0 + rng.randf_range(-lump, lump)
		var shade := lerpf(shade_low, 1.0, smoothstep(-0.8, 0.7, v.y))
		vertex(mat, centre + v * radius * k, (v / radius).normalized(), Color(shade, shade, shade, sway))
	for f in range(0, faces.size(), 3):
		index(mat, first + faces[f], first + faces[f + 2], first + faces[f + 1])


## One textured leaf card around `p`, lit as part of the mass centred on `mass`.
func card(mat: String, p: Vector3, size: float, mass: Vector3, shade: float, sway: float,
		rng: RandomNumberGenerator, upright := false) -> void:
	var out := (p - mass).normalized()
	var face := (out + Vector3(rng.randf_range(-0.7, 0.7), rng.randf_range(-0.3, 0.9), rng.randf_range(-0.7, 0.7))).normalized()
	if upright:
		face = Vector3(face.x, 0.0, face.z).normalized()
	var u := face.cross(Vector3.UP if absf(face.y) < 0.95 else Vector3.RIGHT).normalized()
	var v := u.cross(face)
	if not upright:
		var roll := rng.randf() * TAU
		var u2 := u * cos(roll) + v * sin(roll)
		v = v * cos(roll) - u * sin(roll)
		u = u2
	var normal := (out + Vector3.UP * 0.25).normalized()
	var col := Color(shade, shade, shade, sway)
	var h := size * 0.5
	var i := vertex(mat, p - u * h + v * h, normal, col, Vector2(0, 0))
	vertex(mat, p + u * h + v * h, normal, col, Vector2(1, 0))
	vertex(mat, p + u * h - v * h, normal, col, Vector2(1, 1))
	vertex(mat, p - u * h - v * h, normal, col, Vector2(0, 1))
	index(mat, i, i + 1, i + 2)
	index(mat, i, i + 2, i + 3)


func triangle_count() -> int:
	var n := 0
	for s in _surfaces.values():
		n += s.i.size() / 3
	return n


func build(material: Callable) -> ArrayMesh:
	var mesh := ArrayMesh.new()
	for mat in _surfaces:
		var s: Dictionary = _surfaces[mat]
		var a := []
		a.resize(Mesh.ARRAY_MAX)
		a[Mesh.ARRAY_VERTEX] = s.v
		a[Mesh.ARRAY_NORMAL] = s.n
		a[Mesh.ARRAY_COLOR] = s.c
		a[Mesh.ARRAY_TEX_UV] = s.u
		a[Mesh.ARRAY_INDEX] = s.i
		mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, a)
		mesh.surface_set_material(mesh.get_surface_count() - 1, material.call(mat))
	return mesh
