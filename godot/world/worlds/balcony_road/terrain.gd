extends "../../core/tiled_terrain.gd"
## The land behind the rock faces, the road, the river and the faces
## themselves (cliffs.gd).

const Cliffs := preload("cliffs.gd")
const TILE := 240.0

var cliffs: Cliffs


func begin(cached: Array = []) -> void:
	# The cache holds [the tiles, the cliffs' meshes].
	if cached.size() == 2:
		_built = cached[0]
		cliffs.stash = cached[1]
		return
	super()


func arrays() -> Array:
	return [_built, cliffs.stash]


func _land() -> void:
	var span := Vector2(land.size - Vector2i.ONE) * Landscape.GRID
	for cz in ceili(span.y / TILE):
		for cx in ceili(span.x / TILE):
			var o := land.origin + Vector2(cx, cz) * TILE
			var mid := o + Vector2(TILE, TILE) * 0.5
			var d: float = route.nearest(mid.x, mid.y, 700.0)[0]
			_jobs.append(_tile.bind(o, TILE, 6.0 if d < 280.0 else 12.0 if d < 700.0 else 30.0, 0.7))


func _colour(x: float, z: float) -> Color:
	return Color(land.woodness(x, z), 0.0, 0.0)


func _beyond(parent: Node3D) -> void:
	_river(parent)
	cliffs.build(parent)


func _river(parent: Node3D) -> void:
	var w := land.water
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var along := 0.0
	for i in w.size():
		var d := w[mini(i + 1, w.size() - 1)] - w[maxi(i - 1, 0)]
		var width := 13.0 + sin(i * 0.11) * 3.0 + sin(i * 0.037) * 2.5
		var side := Vector3(-d.z, 0, d.x).normalized() * width
		v.append(w[i] - side)
		v.append(w[i] + side)
		if i > 0:
			along += w[i].distance_to(w[i - 1])
		uv.append(Vector2(-1, along))
		uv.append(Vector2(1, along))
		nor.append(Vector3.UP)
		nor.append(Vector3.UP)
	for i in w.size() - 1:
		var a := i * 2
		idx.append_array([a, a + 3, a + 1, a, a + 2, a + 3])
	_instance(parent, _mesh(v, nor, PackedColorArray(), uv, idx), world.water_material())
