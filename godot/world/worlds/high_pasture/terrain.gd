extends "../../core/tiled_terrain.gd"
## The ground in square tiles, finer near the road, the tarns' water and the road.

const TILE := 192.0

## Tiles to a side of the squares that are drawn in one piece: tile by tile the
## ground is far more draw calls than triangles.
const JOIN := 3

func _land() -> void:
	var reach: float = land.REACH
	var side := ceili(reach * 2.0 / TILE)
	var squares := {}
	for cz in side:
		for cx in side:
			var o := land.origin + Vector2(cx, cz) * TILE
			var mid := o + Vector2(TILE, TILE) * 0.5
			var d: float = route.nearest(mid.x, mid.y, 620.0)[0]
			var key := Vector2i(cx / JOIN, cz / JOIN)
			if not squares.has(key):
				squares[key] = []
			squares[key].append([o, 3.0 if d < 165.0 else 8.0 if d < 560.0 else 32.0])
	for tiles: Array in squares.values():
		_jobs.append(_square.bind(tiles))


func _beyond(parent: Node3D) -> void:
	for n in land.lakes.size():
		var lake: Array = land.lakes[n]
		var plane := PlaneMesh.new()
		plane.size = Vector2.ONE * maxf(lake[2], lake[3]) * 2.6
		var mi := MeshInstance3D.new()
		mi.mesh = plane
		mi.material_override = world.lake_material(n)
		mi.position = Vector3(lake[0], lake[4], lake[1])
		parent.add_child(mi)
	for t: Dictionary in land.torrents:
		_torrent(parent, t.line)


## The water of a torrent: a ribbon lying in its bed. UV = (across -1..1, m down).
func _torrent(parent: Node3D, line: Array) -> void:
	var v := PackedVector3Array()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var run := 0.0
	var last := Vector2(line[0][0], line[0][1])
	for i in line.size() - 1:
		var a := Vector2(line[i][0], line[i][1])
		var b := Vector2(line[i + 1][0], line[i + 1][1])
		var side := (b - a).normalized().orthogonal()
		for k in 8:
			var p := a.lerp(b, k / 8.0)
			run += p.distance_to(last)
			last = p
			var y: float = land.height(p.x, p.y) + 0.45
			for e in [-1.0, 1.0]:
				var q: Vector2 = p + side * e * 4.2
				v.append(Vector3(q.x, y, q.y))
				uv.append(Vector2(e, run))
	for i in v.size() / 2 - 1:
		var a := i * 2
		idx.append_array([a, a + 1, a + 3, a, a + 3, a + 2])
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_TEX_UV] = uv
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = world.torrent_material()
	parent.add_child(mi)


func _square(tiles: Array) -> Array:
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	for t: Array in tiles:
		var tile := _tile(t[0], TILE, t[1], 0.5)
		var first := v.size()
		v.append_array(tile[0])
		nor.append_array(tile[1])
		col.append_array(tile[2])
		for k: int in tile[3]:
			idx.append(first + k)
	return [v, nor, col, idx]


## Vertex colour: r scree, g closeness to a lake shore, b to a torrent.
func _colour(x: float, z: float) -> Color:
	var wet := 0.0
	for lake: Array in land.lakes:
		wet = maxf(wet, 1.0 - smoothstep(1.0, 1.18, land.shore(x, z, lake)))
	return Color(land.scree(x, z).x, wet, 1.0 - smoothstep(5.0, 13.0, land.torrent(x, z)))
