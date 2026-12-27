extends RefCounted
## Mountains with weight, for the leaf-painted manner: a heightfield hung on a
## skeleton of crests, so that flanks are broad and smooth, gullies run down
## them and a glacier can lie in the valley between two arms. Snow, rock and
## brush strokes are painted by the shader (shaders/peaks.gdshader), not cut
## into the geometry.
##
## spec: {at: Vector2 (x, z), foot: y of the foot, seed, spacing: grid step in m,
## crests: [[Vector3(x, height above the foot, z), ...], ...] relative to `at`,
## steep: fall in metres of height per metre away from a crest, gully: depth of
## the gullies, glacier: [Vector3, ...] centre line with half widths in
## `widths`, teeth: height of the tree line along the crests}.

## `shape`, kept on disk: the mountains took seconds at every start. The name
## carries the spec and this script, so that a change to either shapes anew.
static func shaped(spec: Dictionary) -> Array:
	var script := (load(World.root().path_join("kits/leafpaint/peaks.gd")) as Script)
	var path := "%s/peak-%s.bin" % [WorldCache.DIR, (var_to_str(spec) + script.source_code).md5_text()]
	var f := FileAccess.open_compressed(path, FileAccess.READ, FileAccess.COMPRESSION_ZSTD)
	if f:
		var kept: Variant = f.get_var()
		if kept is Array:
			return kept
	var parts := shape(spec)
	DirAccess.make_dir_recursive_absolute(WorldCache.DIR)
	f = FileAccess.open_compressed(path + ".part", FileAccess.WRITE, FileAccess.COMPRESSION_ZSTD)
	if f:
		f.store_var(parts)
		f.close()
		DirAccess.rename_absolute(path + ".part", path)
	return parts


## Shapes all the mountains, one to a worker thread, and hangs them in the scene.
static func build_all(parent: Node3D, specs: Array, materials: Array) -> void:
	var made := []
	made.resize(specs.size())
	var group := WorkerThreadPool.add_group_task(func(k: int) -> void: made[k] = shaped(specs[k]), specs.size())
	WorkerThreadPool.wait_for_group_task_completion(group)
	for k in specs.size():
		for part: Array in made[k]:
			_add(parent, specs[k], materials[k], part)


## The vertex arrays of one mountain (and of its tree line). Pure: runs on any
## thread.
static func shape(spec: Dictionary) -> Array:
	var noise := FastNoiseLite.new()
	noise.seed = spec.seed
	noise.frequency = 1.0
	var steep: float = spec.get("steep", 1.0)
	var gully: float = spec.get("gully", 110.0)
	var ice: Array = spec.get("glacier", [])
	var widths: Array = spec.get("widths", [])
	var segments := []
	var lo := Vector2(1e9, 1e9)
	var hi := -lo
	var top := 0.0
	for crest: Array in spec.crests:
		for i in crest.size() - 1:
			segments.append([crest[i], crest[i + 1]])
		for p: Vector3 in crest:
			var reach := p.y / steep * 1.15 + 60.0
			lo = lo.min(Vector2(p.x - reach, p.z - reach))
			hi = hi.max(Vector2(p.x + reach, p.z + reach))
			top = maxf(top, p.y)
	# Nobody rides behind the range: the far flanks are cut short.
	var back := 1e9
	for crest: Array in spec.crests:
		for p: Vector3 in crest:
			back = minf(back, p.z)
	lo.y = maxf(lo.y, back - 550.0)
	var step: float = spec.get("spacing", 30.0)
	var cols := ceili((hi.x - lo.x) / step) + 1
	var rows := ceili((hi.y - lo.y) / step) + 1
	var v := PackedVector3Array()
	var col := PackedColorArray()
	var uv := PackedVector2Array()
	v.resize(cols * rows)
	col.resize(cols * rows)
	uv.resize(cols * rows)
	for j in rows:
		for i in cols:
			var x := lo.x + i * step
			var z := lo.y + j * step
			# Bent, so that no flank is a plane and no crest a ruled line.
			var wx := x + noise.get_noise_2d(x * 0.0022, z * 0.0022) * 150.0 + noise.get_noise_2d(x * 0.008, z * 0.008) * 40.0
			var wz := z + noise.get_noise_2d(z * 0.0022 + 31.0, x * 0.0022) * 150.0
			var h := -120.0
			var near := 1e9
			for s: Array in segments:
				var a: Vector3 = s[0]
				var b: Vector3 = s[1]
				var ab := Vector2(b.x - a.x, b.z - a.z)
				var t := clampf((Vector2(wx - a.x, wz - a.z)).dot(ab) / maxf(ab.length_squared(), 1.0), 0.0, 1.0)
				var d := Vector2(wx - a.x - ab.x * t, wz - a.z - ab.y * t).length()
				var crest := lerpf(a.y, b.y, t)
				# Steep under the crest, easing out towards the foot.
				var fall := d * steep * (1.45 - 0.55 * smoothstep(0.0, crest / steep, d))
				if crest - fall > h:
					h = crest - fall
					near = d
			var rib := 1.0 - absf(noise.get_noise_2d(wx * 0.006, wz * 0.0028))
			var spur := 1.0 - absf(noise.get_noise_2d(wx * 0.0024 + 7.0, wz * 0.0024))
			h += (rib * rib - 0.75) * gully * smoothstep(20.0, 420.0, near) + (spur * spur - 0.7) * gully * 1.3 * smoothstep(60.0, 500.0, near)
			h += noise.get_noise_2d(x * 0.02, z * 0.02) * 14.0 + noise.get_noise_2d(x * 0.009, z * 0.009) * 18.0
			var mask := 0.0
			var wall := 0.0
			var across := 0.0
			var along := 0.0
			var run := 0.0
			for k in ice.size() - 1:
				var a: Vector3 = ice[k]
				var b: Vector3 = ice[k + 1]
				var ab := Vector2(b.x - a.x, b.z - a.z)
				var t := clampf(Vector2(x - a.x, z - a.z).dot(ab) / ab.length_squared(), 0.0, 1.0)
				var off := Vector2(x - a.x - ab.x * t, z - a.z - ab.y * t)
				var w := lerpf(widths[k], widths[k + 1], t) * (1.0 + noise.get_noise_2d(run + t * ab.length(), 3.0 + signf(off.cross(ab))) * 0.25)
				var u := off.length() / w
				if u < 2.4:
					var bed := lerpf(a.y, b.y, t) + 26.0 * maxf(1.0 - u * u, 0.0)
					# The valley walls stand above the ice.
					var cut := 1.0 - smoothstep(1.0, 2.4, u)
					var level := lerpf(h, bed + maxf(u - 1.0, 0.0) * w * 0.35, cut)
					if 1.0 - smoothstep(0.9, 1.1, u) > mask:
						mask = 1.0 - smoothstep(0.9, 1.1, u)
						across = clampf(u * signf(off.cross(ab)), -1.2, 1.2)
						along = run + t * ab.length()
					h = level
					wall = maxf(wall, smoothstep(0.9, 1.15, u) * (1.0 - smoothstep(1.5, 2.3, u)))
				run += ab.length()
			var n := j * cols + i
			v[n] = Vector3(x, h, z)
			col[n] = Color(mask, 0, 1.0 if wall > 0.45 else wall * 2.0)
			uv[n] = Vector2(across, along)
	var nor := PackedVector3Array()
	nor.resize(cols * rows)
	var idx := PackedInt32Array()
	for j in rows:
		for i in cols:
			var dx := v[j * cols + mini(i + 1, cols - 1)] - v[j * cols + maxi(i - 1, 0)]
			var dz := v[mini(j + 1, rows - 1) * cols + i] - v[maxi(j - 1, 0) * cols + i]
			nor[j * cols + i] = dz.cross(dx).normalized()
	for j in rows - 1:
		for i in cols - 1:
			var a := j * cols + i
			if maxf(maxf(v[a].y, v[a + 1].y), maxf(v[a + cols].y, v[a + cols + 1].y)) < -60.0:
				continue
			idx.append_array([a, a + 1, a + cols + 1, a, a + cols + 1, a + cols])
	var parts := [_arrays(v, nor, col, uv, idx)]
	if spec.has("teeth"):
		parts.append(_teeth(spec, v, nor, cols, rows, noise))
	return parts


## Little rounded firs standing along the skyline and over the upper slopes of
## a wooded spur, so that its edge is notched and not ruled.
static func _teeth(spec: Dictionary, ground: PackedVector3Array, normals: PackedVector3Array, cols: int, rows: int,
		noise: FastNoiseLite) -> Array:
	var rng := RandomNumberGenerator.new()
	rng.seed = spec.seed + 1
	var v := PackedVector3Array()
	var nor := PackedVector3Array()
	var col := PackedColorArray()
	var uv := PackedVector2Array()
	var idx := PackedInt32Array()
	var size: float = spec.teeth
	for j in range(1, rows - 1):
		for i in range(1, cols - 1):
			var p := ground[j * cols + i]
			if p.y < 30.0 or noise.get_noise_2d(p.x * 0.004, p.z * 0.004) < -0.05:
				continue
			for k in 3:
				var at := p + Vector3(rng.randf_range(-20, 20), -4.0, rng.randf_range(-20, 20))
				var h := size * rng.randf_range(0.6, 1.3)
				var n := normals[j * cols + i]
				var first := v.size()
				for q: Vector2 in [Vector2(0, 1.0), Vector2(0.22, 0.55), Vector2(0.34, 0.08), Vector2(0.0, 0.0),
						Vector2(-0.34, 0.08), Vector2(-0.22, 0.55)]:
					v.append(at + Vector3(q.x * h, q.y * h, 0))
					nor.append(n)
					col.append(Color(0, 1.0, 0))
					uv.append(Vector2(q.y, rng.randf()))
				for q in range(1, 5):
					idx.append_array([first, first + q, first + q + 1])
	return _arrays(v, nor, col, uv, idx)


static func _arrays(v: PackedVector3Array, nor: PackedVector3Array, col: PackedColorArray, uv: PackedVector2Array,
		idx: PackedInt32Array) -> Array:
	var a := []
	a.resize(Mesh.ARRAY_MAX)
	a[Mesh.ARRAY_VERTEX] = v
	a[Mesh.ARRAY_NORMAL] = nor
	a[Mesh.ARRAY_COLOR] = col
	a[Mesh.ARRAY_TEX_UV] = uv
	a[Mesh.ARRAY_INDEX] = idx
	return a


static func _add(parent: Node3D, spec: Dictionary, material: Material, a: Array) -> void:
	if (a[Mesh.ARRAY_INDEX] as PackedInt32Array).is_empty():
		return
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, a)
	var mi := MeshInstance3D.new()
	mi.mesh = mesh
	mi.material_override = material
	mi.position = Vector3(spec.at.x, spec.foot, spec.at.y)
	mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mi)
