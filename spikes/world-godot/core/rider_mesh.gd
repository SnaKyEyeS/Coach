class_name RiderMesh
extends RefCounted
## The riders of a field, one mesh for all their parts, at three levels of
## detail: whole near by, with half the sides further off, and a few dozen
## faces where he is a dozen pixels. Each vertex carries UV2 = (colour slot,
## part); the field's shader places the part and colours it. The first two
## levels are the view's own rider's geometry.

enum Level {NEAR, MIDDLE, FAR}

static var _meshes := {}  ## Level -> ArrayMesh; the same in every world


## Gives the model surface names in place of materials.
class Names extends World:
	func rider_material(part: String) -> Material:
		var material := StandardMaterial3D.new()
		material.resource_name = part
		return material

	func rider_shadow() -> Material:
		return null


static func get_level(level: Level) -> ArrayMesh:
	if not _meshes.has(level):
		_meshes[level] = _build(level)
	return _meshes[level]


static func _build(level: Level) -> ArrayMesh:
	var rider := Rider.new(Names.new())
	var parts: Array[Node3D]
	if level == Level.FAR:
		parts = _plain(rider)
	else:
		if level == Level.MIDDLE:
			rider.detail = 0.45
		parts = rider.shape()
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var uv2 := PackedVector2Array()
	var idx := PackedInt32Array()
	for part in parts.size():
		for child in parts[part].get_children():
			var mi := child as MeshInstance3D
			if not mi:
				continue
			var source: Array = (mi.mesh.get_mesh_arrays() if mi.mesh is PrimitiveMesh else mi.mesh.surface_get_arrays(0))
			var first := v.size()
			var turn := mi.transform.basis.inverse().transposed()
			var tag := Vector2(_slot(part, mi.material_override.resource_name, mi), part)
			for p: Vector3 in source[Mesh.ARRAY_VERTEX]:
				v.append(mi.transform * p)
				uv2.append(tag)
			for n: Vector3 in source[Mesh.ARRAY_NORMAL]:
				nor.append((turn * n).normalized())
			for i: int in source[Mesh.ARRAY_INDEX]:
				idx.append(first + i)
	if level == Level.FAR:
		for node in parts:
			node.free()
	rider.free()
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = v
	arrays[Mesh.ARRAY_NORMAL] = nor
	arrays[Mesh.ARRAY_TEX_UV2] = uv2
	arrays[Mesh.ARRAY_INDEX] = idx
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return mesh


static func _slot(part: int, surface: String, mi: MeshInstance3D) -> int:
	match surface:
		"frame":
			return RiderLooks.Slot.FRAME
		"black":
			return RiderLooks.Slot.BLACK
		"shorts":
			return RiderLooks.Slot.SHORTS
		"skin":
			return RiderLooks.Slot.SKIN
		"helmet":
			return RiderLooks.Slot.HELMET
		"shoe":
			return RiderLooks.Slot.SHOE
		"rim":
			return RiderLooks.Slot.RIM
		"jersey":
			var arm := part >= RiderPose.Part.ARMS and part < RiderPose.Part.LEGS
			return RiderLooks.Slot.SLEEVE if arm else RiderLooks.Slot.JERSEY
		_:
			# The rider's own stripes. The band round his chest is the
			# pattern's to draw; the collar, cuffs, hems and socks stay.
			if part == RiderPose.Part.UPPER and mi.mesh.get_aabb().position.z > -0.2:
				return RiderLooks.Slot.JERSEY
			return RiderLooks.Slot.ACCENT


## The far rider: the same parts, each a few faces.
static func _plain(rider: Rider) -> Array[Node3D]:
	var parts: Array[Node3D] = []
	for i in RiderPose.Part.COUNT:
		parts.append(Node3D.new())
	var at := func(y: float, r: float) -> Array: return [Vector3(0, y, 0), r, r]
	var body := parts[RiderPose.Part.BODY]
	var seat := Vector3(0, 0.80, 0.19)
	var head := Vector3(0, 0.83, -0.40)
	for tube: Array in [[RiderPose.BB, seat], [RiderPose.BB, head], [seat, head], [seat, RiderPose.REAR],
			[RiderPose.BB, RiderPose.REAR], [head, RiderPose.FRONT]]:
		rider._loft(body, "frame", [[tube[0], 0.02, 0.02], [tube[1], 0.02, 0.02]], 3)
	rider._loft(body, "black", [[Vector3(-0.2, 0.9, -0.53), 0.015, 0.015], [Vector3(0.2, 0.9, -0.53), 0.015, 0.015]], 3)
	for wheel: int in [RiderPose.Part.REAR_WHEEL, RiderPose.Part.FRONT_WHEEL]:
		rider.detail = 0.25
		rider._ring(parts[wheel], RiderPose.WHEEL - 0.06, RiderPose.WHEEL, 0.015, "black")
		rider.detail = 1.0
	rider._loft(parts[RiderPose.Part.HIPS], "shorts", [[RiderPose.PELVIS + Vector3(0, -0.06, 0.04), 0.09, 0.06],
		[RiderPose.PELVIS + Vector3(0, 0.07, -0.01), 0.12, 0.09]], 6)
	var upper := parts[RiderPose.Part.UPPER]
	rider._loft(upper, "jersey", [[Vector3(0, 1.075, 0.165), 0.12, 0.09], [Vector3(0, 1.185, 0.015), 0.118, 0.085],
		[Vector3(0, 1.31, -0.17), 0.178, 0.098], [Vector3(0, 1.365, -0.29), 0.11, 0.06]], 6)
	rider._loft(upper, "skin", [[Vector3(0, 1.37, -0.31), 0.05, 0.05], [Vector3(0, 1.5, -0.405), 0.075, 0.08]], 5)
	rider._loft(upper, "helmet", [[Vector3(0, 1.55, -0.49), 0.06, 0.04], [Vector3(0, 1.575, -0.41), 0.115, 0.07],
		[Vector3(0, 1.545, -0.31), 0.06, 0.04]], 6)
	for side in 2:
		var arm := RiderPose.Part.ARMS + 2 * side
		rider._loft(parts[arm], "jersey", [at.call(0.0, 0.058), at.call(0.17, 0.042)], 4)
		rider._loft(parts[arm], "skin", [at.call(0.17, 0.038), at.call(RiderPose.UPPER_ARM, 0.035)], 4)
		rider._loft(parts[arm + 1], "skin", [at.call(0.0, 0.036), at.call(RiderPose.FOREARM, 0.03)], 4)
		var leg := RiderPose.Part.LEGS + 5 * side
		rider._loft(parts[leg], "shorts", [at.call(-0.03, 0.075), at.call(0.36, 0.052)], 4)
		rider._loft(parts[leg], "skin", [at.call(0.36, 0.048), at.call(RiderPose.THIGH, 0.042)], 4)
		rider._loft(parts[leg + 1], "skin", [at.call(0.0, 0.045), at.call(0.3, 0.028)], 4)
		rider._loft(parts[leg + 1], "stripe", [at.call(0.3, 0.031), at.call(RiderPose.SHIN, 0.03)], 4)
		rider._loft(parts[leg + 2], "shoe", [[Vector3(0, 0.065, 0.11), 0.042, 0.04], [Vector3(0, 0.03, -0.1), 0.04, 0.018]], 4)
	return parts
