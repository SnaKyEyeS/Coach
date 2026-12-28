extends World
## What every leaf-painted world does the same way: unshaded materials picked
## from the world's palette, level-of-detail bands, leaf masses and ground
## plants, the climbing camera, light shafts and drifting motes. A world sets
## `look` in its _init and supplies its meshes and scatter rules.

const Kit := preload("kit.gd")
const Land := preload("land.gd")
var SHADERS := World.root().path_join("kits/leafpaint/shaders") + "/"

## Level-of-detail bands: [from, to], metres. The core grows and shrinks each
## instance across the hand-over (plants.gdshaderinc). Band 0 is unused.
const BANDS := [Vector2(), Vector2(0, 40), Vector2(40, 129), Vector2(129, 402), Vector2(0, 33), Vector2(33, 82),
	Vector2(0, 61), Vector2(0, 84)]

## Keys: sun [azimuth, elevation]; ramps {surface: six colours}; paints {surface:
## [colour, extra shader parameters]}; sky, ground {uniform: value}; road [[a, b]
## per surface]; grass [a, b] on the road; water [deep, sky]; ridges [colours],
## haze; rider {part: colour}.
var look := {}

var _materials := {}
var _rider_parts: Array[ShaderMaterial] = []
var _noise := FastNoiseLite.new()
var _route: Route
var _lit: Array[ShaderMaterial] = []  ## ground and road, which take tree shadows
var _noise_map: ImageTexture


## The lattice of tnoise.gdshaderinc: 256 x 256 random values.
func _lattice() -> ImageTexture:
	if not _noise_map:
		var rng := RandomNumberGenerator.new()
		rng.seed = 256
		var bytes := PackedByteArray()
		bytes.resize(65536)
		for i in 65536:
			bytes[i] = rng.randi() % 256
		_noise_map = ImageTexture.create_from_image(Image.create_from_data(256, 256, false, Image.FORMAT_R8, bytes))
	return _noise_map


## Ground and road are drawn after the plants, so that nothing hidden behind a
## leaf is ever shaded: on the Intel GPU their fragments are the dearest.
func _underfoot(m: ShaderMaterial) -> ShaderMaterial:
	m.set_shader_parameter("lattice", _lattice())
	m.render_priority = 1
	_lit.append(m)
	return m


func to_sun() -> Vector3:
	var az := deg_to_rad(look.sun[0])
	var el := deg_to_rad(look.sun[1])
	return Vector3(sin(az) * cos(el), sin(el), -cos(az) * cos(el))


func _material(shader: String, params: Dictionary) -> ShaderMaterial:
	var m := ShaderMaterial.new()
	m.shader = load(SHADERS + shader + ".gdshader")
	for k in params:
		m.set_shader_parameter(k, params[k])
	return m


func _paint(colour: String, extra := {}) -> ShaderMaterial:
	var params := {"albedo": Color(colour), "to_sun": to_sun()}
	params.merge(extra)
	return _material("paint", params)


## Materials by the surface names used in the meshes.
func part(name: String) -> Material:
	if _materials.has(name):
		return _materials[name]
	var m: ShaderMaterial
	var tree := name.rstrip("0123")
	if tree in ["needle", "pine"]:
		return _needles(name, tree, name.substr(tree.length()))
	if look.ramps.has(name):
		var params := {"to_sun": to_sun(), "sway": 0.035}
		if look.has("deep_haze"):
			params.merge({"deep_haze": Color(look.deep_haze[0]), "deep_amount": look.deep_haze[1]})
		for i in 6:
			params["c%d" % i] = Color(look.ramps[name][i])
		match name:
			"grass":
				params.merge({"calm": look.get("calm", 0.0) * 0.9})
				params.merge({"leaf_weight": 0.3, "height_weight": 0.6, "sun_weight": 0.0, "dapple": 0.55, "sway": 0.07}, true)
			"fern":
				params.merge({"calm": look.get("calm", 0.0) * 0.9})
				params.merge({"leaf_weight": 0.2, "height_weight": 0.45, "sun_weight": 0.0, "dapple": 0.5, "sway": 0.05}, true)
		if name == "leaf":
			params.merge({"calm": look.get("calm", 0.0), "sway": 0.02}, true)
		m = _material("puff" if name == "puff" else "leaf", params)
	elif look.paints.has(name):
		m = _paint(look.paints[name][0], look.paints[name][1])
		if name.begins_with("flower"):
			m.set_shader_parameter("near_shrink", 3.6)
	else:
		m = _paint("#ff00ff")
	_materials[name] = m
	return m


func _needles(name: String, tree: String, level: String) -> Material:
	var params := {"to_sun": to_sun(), "card": level >= "2"}
	for i in 6:
		params["c%d" % i] = Color(look.ramps[tree][i])
	var m := _material("needles", params)
	_materials[name] = m
	return m


func sky_material() -> Material:
	var params: Dictionary = look.sky.duplicate()
	params["to_sun"] = to_sun()
	return _material("sky", params)


## The fields of shaders/ground.gdshader; a meadow has none.
func map_parcel(land: Landscape, x: float, z: float) -> int:
	if look.ground.get("meadow", false):
		return 0
	var cell: Vector2i = land.field(x, z)[0]
	return (cell.x + 5000) * 10000 + cell.y + 5000


func ground_material(land: Landscape) -> Material:
	var params: Dictionary = look.ground.duplicate()
	params.merge({"fields": ImageTexture.create_from_image(land.field_image), "field_size": Landscape.FIELD, "to_sun": to_sun()})
	_lit.clear()
	return _underfoot(_material("ground", params))


func road_material(surface: int) -> Material:
	var colours: Array = look.road[surface]
	var m := _material("road", {"surface": surface, "albedo": Color(colours[0]), "albedo_2": Color(colours[1]),
		"grass": Color(look.grass[0]), "grass_2": Color(look.grass[1]),
		"shade_tint": look.get("road_shade", Color(0.68, 0.72, 0.74)), "sun_tint": Color(1.85, 1.72, 1.28),
		"open_coins": look.get("open_coins", 0.35), "canopy_coins": look.get("road_coins", 1.0), "sunlit": look.get("sunlit", 0.0)})
	return _underfoot(m)


func water_material() -> Material:
	return _material("water", {"deep": Color(look.water[0]), "sky": Color(look.water[1])})


func ridge_material(layer: int) -> Material:
	var m := ShaderMaterial.new()
	m.shader = load(World.root().path_join("core/shaders/ridge.gdshader"))
	var n: int = look.ridges.size()
	m.set_shader_parameter("near_colour", Color(look.ridges[mini(layer, n - 1)]))
	m.set_shader_parameter("haze", Color(look.haze))
	m.set_shader_parameter("amount", [0.1, 0.16, 0.22, 0.3][mini(layer, 3)])
	m.set_shader_parameter("mist", 0.6)
	return m


## A race's gantries: painted like the kit's built things, the colours in the vertices.
func gantry_material() -> Material:
	return _paint("#ffffff", {"vertex_shade": 1.0, "shade": Color(0.6, 0.62, 0.72)})


func rider_material(name: String) -> Material:
	if name == "shadow":
		return _material("shadow", {"colour": Color("#0c1a18"), "strength": 0.5})
	var m := _paint(look.rider[name], {"rim": 0.0 if name in ["shorts", "black"] else 0.85, "shade": Color(0.66, 0.66, 0.8)})
	_rider_parts.append(m)
	return m


func update(_s: float, canopy: float) -> void:
	for m in _rider_parts:
		m.set_shader_parameter("dapple", canopy * 0.55)


func make_land(route: Route) -> Landscape:
	_route = route
	return Land.new(route, land_rules())


# --- planting ---------------------------------------------------------------

## Plants `kind` for its band of detail.
func _lod(p: Planting, kind: String, t: Transform3D, band: int, custom: Color, cell := 32) -> void:
	p.put(kind, t, cell, BANDS[band].x, BANDS[band].y, custom)


## One leaf mass, at every distance. Needs meshes clump0, clump1, clump2.
func _mass(p: Planting, at: Vector3, size: float, tone: float, canopy: float, flat := 1.0) -> void:
	var t := p.xform(at, Vector3(size, size * flat, size), p.rng.randf() * TAU,
		Vector3(p.rng.randf_range(-0.3, 0.3), 0, p.rng.randf_range(-0.3, 0.3)))
	var custom := Color(tone, p.rng.randf(), canopy, 0)
	_lod(p, "clump0", t, 1, custom)
	_lod(p, "clump1", t, 2, custom)
	_lod(p, "clump2", t, 3, custom)


## A plant on the ground: fern0, grass and herbs shrink away at their distance.
func _ground(p: Planting, kind: String, at: Vector3, size: float, tone: float, canopy: float, range_end := 70.0) -> void:
	var t := p.xform(at, Vector3.ONE * size, p.rng.randf() * TAU)
	var custom := Color(tone, p.rng.randf(), canopy, 0)
	if kind.begins_with("flower"):
		p.put(kind, t, 40, 0.0, range_end, custom)
	else:
		_lod(p, kind, t, 4 if kind == "fern0" else (7 if range_end > 70.0 else 6), custom)


## Draws each cell's two variants as one: for kinds whose meshes do not differ
## enough to pay for twice the draw calls. Call at the end of a planting job.
func _batch(p: Planting) -> void:
	for key: Array in p._bins.keys():
		if key[1] == 1:
			var other := key.duplicate()
			other[1] = 0
			if not p._bins.has(other):
				p._bins[other] = []
			p._bins[other].append_array(p._bins[key])
			p._bins.erase(key)


## The shadows of the standing things, painted into a map that the ground and
## the road read. Call from extras() (the plants are spawned by then). `casts`:
## {mesh kind: [trunk width, trunk length, crown radius, crown distance]}, in
## metres at scale 1, lengths along the way the light falls.
func _shade_map(root: Node3D, p: Planting, casts: Dictionary, stands := []) -> void:
	const TEXEL := 0.7
	var lo := Vector2(1e9, 1e9)
	var hi := -lo
	for at in p.route.pos:
		lo = lo.min(Vector2(at.x, at.z))
		hi = hi.max(Vector2(at.x, at.z))
	lo -= Vector2(90, 90)
	hi += Vector2(90, 90)
	var w := mini(ceili((hi.x - lo.x) / TEXEL), 4096)
	var h := mini(ceili((hi.y - lo.y) / TEXEL), 8192)
	var map := PackedByteArray()
	map.resize(w * h)
	var sun := to_sun()
	var fall := Vector2(-sun.x, -sun.z).normalized()
	var side := Vector2(-fall.y, fall.x)
	var by_mesh := {}
	for key: String in p._meshes:
		var kind := key.get_slice("/", 0)
		if casts.has(kind):
			by_mesh[p._meshes[key]] = casts[kind]
	var casters := root.get_children().filter(func(n: Node) -> bool:
		return n is MultiMeshInstance3D and by_mesh.has(n.multimesh.mesh))
	# Painted once and kept: reading every caster's instances back from the GPU
	# took up to 18 s of each start on a busy machine.
	var key := [w, h, lo, casts, stands, sun, (get_script() as Script).source_code.md5_text(),
		casters.map(func(n: MultiMeshInstance3D) -> Array: return [n.position, n.multimesh.instance_count])]
	var path := "%s/shade-%s.bin" % [WorldCache.DIR, var_to_str(key).md5_text()]
	var kept := FileAccess.open_compressed(path, FileAccess.READ, FileAccess.COMPRESSION_ZSTD)
	if kept:
		var bytes: Variant = kept.get_var()
		if bytes is PackedByteArray and bytes.size() == w * h:
			_apply_shade(bytes, w, h, lo, TEXEL)
			return
	for node: MultiMeshInstance3D in casters:
		var c: Array = by_mesh[node.multimesh.mesh]
		var buffer: PackedFloat32Array = node.multimesh.buffer
		for i in node.multimesh.instance_count:
			var o: int = i * 16
			var x: float = node.position.x + buffer[o + 3]
			var z: float = node.position.z + buffer[o + 11]
			if x < lo.x or z < lo.y or x >= hi.x or z >= hi.y or p.route.nearest(x, z, 60.0)[0] > 45.0:
				continue
			var size := Vector3(buffer[o], buffer[o + 4], buffer[o + 8]).length()
			var from := Vector2(x, z)
			# The trunk, a bar; then the crown, a broken oval further along.
			if c[1] > 0.0:
				_stamp(map, w, h, lo, TEXEL, from + fall * c[1] * size * 0.5, fall, side, c[1] * size * 0.55, c[0] * size, 255)
			if c[2] > 0.0:
				var centre: Vector2 = from + fall * c[3] * size
				_stamp(map, w, h, lo, TEXEL, centre, fall, side, c[2] * size * 1.7, c[2] * size, 190)
				for k in 4:
					var off: Vector2 = Vector2.from_angle(k * 1.9 + x) * c[2] * size
					_stamp(map, w, h, lo, TEXEL, centre + off, fall, side, c[2] * size * 0.5, c[2] * size * 0.4, 215)
	if OS.has_environment("SHADE_DEBUG"):
		print("shade map ", w, "x", h, " casters ", by_mesh.size(), " lit ", _lit.size(), " painted ", map.size() - map.count(0), " from ", lo)
	# Set pieces: [place, radius, height].
	for e: Array in stands:
		var centre: Vector2 = Vector2(e[0].x, e[0].z) + fall * e[2] * 1.3
		_stamp(map, w, h, lo, TEXEL, centre, fall, side, e[1] + e[2] * 0.9, e[1], 200)
	DirAccess.make_dir_recursive_absolute(WorldCache.DIR)
	var f := FileAccess.open_compressed(path, FileAccess.WRITE, FileAccess.COMPRESSION_ZSTD)
	if f:
		f.store_var(map)
		f.close()
	_apply_shade(map, w, h, lo, TEXEL)


func _apply_shade(map: PackedByteArray, w: int, h: int, lo: Vector2, texel: float) -> void:
	var texture := ImageTexture.create_from_image(Image.create_from_data(w, h, false, Image.FORMAT_R8, map))
	for m in _lit:
		m.set_shader_parameter("shade_map", texture)
		m.set_shader_parameter("shade_area", Vector4(lo.x, lo.y, 1.0 / (w * texel), 1.0 / (h * texel)))


## A soft-edged ellipse of shadow, half length `a` along `u`, half width `b`.
func _stamp(map: PackedByteArray, w: int, h: int, lo: Vector2, texel: float, centre: Vector2, u: Vector2, v: Vector2,
		a: float, b: float, value: int) -> void:
	b = maxf(b, texel * 0.7)
	var reach := maxf(a, b)
	var i0 := maxi(int((centre.x - reach - lo.x) / texel), 0)
	var i1 := mini(int((centre.x + reach - lo.x) / texel) + 1, w - 1)
	var j0 := maxi(int((centre.y - reach - lo.y) / texel), 0)
	var j1 := mini(int((centre.y + reach - lo.y) / texel) + 1, h - 1)
	for j in range(j0, j1 + 1):
		var dz := lo.y + (j + 0.5) * texel - centre.y
		for i in range(i0, i1 + 1):
			var dx := lo.x + (i + 0.5) * texel - centre.x
			var along := (dx * u.x + dz * u.y) / a
			var across := (dx * v.x + dz * v.y) / b
			var d := along * along + across * across
			if d < 1.0:
				var t := value if d < 0.55 else int(value * (1.0 - d) / 0.45)
				var k := j * w + i
				if t > map[k]:
					map[k] = t


# --- air ----------------------------------------------------------------------

## Sunbeams slanting through the holes in the roof.
func _beams(root: Node3D, p: Planting, colour: Color, strength: float, min_canopy := 0.6) -> void:
	var sun := to_sun()
	var axis := (Vector3(sun.x, 0, sun.z).normalized() * 0.55 + Vector3.UP * 0.84).normalized()
	var list: Array[Transform3D] = []
	var s := 0.0
	while s < p.route.length:
		if p.land.canopy(s) > min_canopy:
			var side := 1.0 if p.rng.randf() < 0.5 else -1.0
			var at := p.route.point(s) + p.route.right(s) * side * p.rng.randf_range(0.0, 3.0)
			var x := axis.cross(Vector3.RIGHT).normalized() * p.rng.randf_range(0.4, 1.4)
			var z := x.cross(axis).normalized()
			list.append(Transform3D(Basis(x, axis * 9.0, z), at + axis * 3.5))
		s += 7.0
	var quad := QuadMesh.new()
	quad.size = Vector2.ONE
	p.multimesh(root, quad, _material("shaft", {"colour": colour, "strength": strength}), list, 20.0)


## Pollen ("motes") and drifting leaves ("falling") around the camera.
func _air(root: Node3D, p: Planting, kinds: Array) -> void:
	for kind: Array in kinds:
		var list: Array[Transform3D] = []
		for i in int(kind[1]):
			list.append(Transform3D(Basis.IDENTITY, Vector3(p.rng.randf() * 30.0, p.rng.randf() * 6.0, p.rng.randf() * 30.0)))
		var quad := QuadMesh.new()
		quad.size = Vector2(2, 2)
		p.multimesh(root, quad, _material(kind[0], {"colour": kind[2]}), list, 100000.0)
