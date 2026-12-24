extends Terrain
## The canyon's mesh: land.gd's lines joined to their neighbours. Faces are
## flat; the shader takes each face's direction from the picture itself.

const Land := preload("land.gd")
const COLUMNS := 24  ## lines per piece
const NEAR := Vector2(-2600.0, 3400.0)  ## where the road runs


func _land() -> void:
	var xs := PackedFloat32Array()
	var x := -7000.0
	while x < NEAR.x:
		xs.append(x)
		x += 40.0 if x > -4200.0 else 80.0
	# A line on both sides of every 8 m, where the wall's blocks break, so that
	# their sides are steps and not slopes.
	x = NEAR.x
	while x < NEAR.y:
		xs.append_array([x + 0.12, x + 4.0, x + 7.88])
		x += 8.0
	while x < 9000.0:
		xs.append(x)
		x += 40.0 if x < 5000.0 else 80.0
	for start in range(0, xs.size() - 1, COLUMNS):
		_jobs.append(_piece.bind(xs.slice(start, start + COLUMNS + 1)))
	var gorge: Land.Gorge = (land as Land).gorge
	for start in range(0, gorge.xs.size() - 1, COLUMNS):
		_jobs.append(gorge.piece.bind(start, mini(start + COLUMNS, gorge.xs.size() - 1)))


func _corridor() -> void:
	pass


func _piece(xs: PackedFloat32Array) -> Array:
	var canyon: Land = land
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var idx := PackedInt32Array()
	var before: Array = []  # per part: [first vertex, count]
	for x in xs:
		var here: Array = []
		for part: PackedVector4Array in canyon.line(x):
			here.append([v.size(), part.size()])
			for p in part:
				v.append(Vector3(x, p.y, p.x))
				nor.append(Vector3.UP)
				# A negative w is the shelf road's cut face or fill.
				col.append(Color(p.z, maxf(p.w, 0.0), maxf(-p.w, 0.0), 1.0))
		if not before.is_empty():
			for k in here.size():
				# The last two parts stand alone: no floor under them.
				var rest := k >= here.size() - 2
				# The mesa's points lead the first part and match one to one:
				# their heights wander, and would not pair by height.
				var head := Land.MESA.size() if k == 0 else 0
				for m: int in head - 1:
					_quad(idx, before[k][0] + m, here[k][0] + m, here[k][0] + m + 1, before[k][0] + m + 1)
				var skip := maxi(head - 1, 0)
				# Cut faces (the odd parts) have the same points everywhere.
				_stitch(v, idx, [before[k][0] + skip, before[k][1] - skip], [here[k][0] + skip, here[k][1] - skip],
					rest or k % 2 == 1)
				if not rest:
					# The floor of the shelf.
					var a: int = before[k][0] + before[k][1] - 1
					var b: int = here[k][0] + here[k][1] - 1
					_quad(idx, a, b, here[k + 1][0], before[k + 1][0])
		before = here
	return [v, nor, col, idx, false]


static func _quad(idx: PackedInt32Array, a: int, b: int, c: int, d: int) -> void:
	idx.append_array([a, b, c, a, c, d])


## Joins two lines' parts. Parts of the same length join point to point; others
## advance whichever side is higher up the wall.
static func _stitch(v: PackedVector3Array, idx: PackedInt32Array, one: Array, two: Array, same: bool) -> void:
	var i: int = one[0]
	var j: int = two[0]
	var end_i: int = i + one[1] - 1
	var end_j: int = j + two[1] - 1
	if same and one[1] == two[1]:
		for k: int in one[1] - 1:
			_quad(idx, i + k, j + k, j + k + 1, i + k + 1)
		return
	while i < end_i or j < end_j:
		var take_i := j >= end_j
		if i < end_i and j < end_j:
			take_i = v[i + 1].y >= v[j + 1].y
		if take_i:
			idx.append_array([i, j, i + 1])
			i += 1
		else:
			idx.append_array([i, j, j + 1])
			j += 1


func _stream(_parent: Node3D) -> void:
	pass


## The far ridges are landmarks here (extras), not rings around the map.
func _ridges(_parent: Node3D) -> void:
	pass
