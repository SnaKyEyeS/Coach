extends RefCounted
## Composes the cloud panoramas of a painted sky and paints them once on the GPU.
## A cloud is [azimuth, base elevation, half width, height] in degrees, azimuth
## as on a compass (north -z). Sky and water materials then sample the result.

const BAKE := preload("res://kits/paintedsky/shaders/cloudbake.gdshader")
const NEAR_SPAN := Vector2(-1.0, 42.0)  ## elevation covered, degrees
const FAR_SPAN := Vector2(-0.5, 13.0)


## `composed` clouds frame the first view; `count` more are strewn round the rest
## of the sky. Returned far to near (highest base last).
static func strew(composed: Array, count: int, base: Vector2, width: Vector2, shape: Vector2, seed: int) -> Array:
	var rng := RandomNumberGenerator.new()
	rng.seed = seed
	var out := composed.duplicate()
	var tries := 0
	while out.size() < composed.size() + count and tries < 2000:
		tries += 1
		var w := rng.randf_range(width.x, width.y)
		var c := [rng.randf_range(-180.0, 180.0), rng.randf_range(base.x, base.y), w, w * rng.randf_range(shape.x, shape.y)]
		var clear := true
		for o: Array in out:
			var gap := absf(wrapf(c[0] - o[0], -180.0, 180.0))
			if gap < (c[2] + o[2]) * 0.85 and absf((c[1] + c[3] * 0.4) - (o[1] + o[3] * 0.4)) < (c[3] + o[3]) * 0.6:
				clear = false
				break
		if clear:
			out.append(c)
	return out


## Adds two one-shot viewports under `parent` and hands their textures to every
## material in `users`. `colours` holds lit, half_lit, shaded and belly.
static func bake(parent: Node, near: Array, far: Array, colours: Dictionary, users: Array) -> void:
	var near_tex := _paint(parent, Vector2i(4096, 768), near, NEAR_SPAN, colours, 1.0)
	var far_colours := {}
	for k in colours:
		far_colours[k] = (colours[k] as Color).lerp(colours.shaded, 0.18)
	var far_tex := _paint(parent, Vector2i(4096, 256), far, FAR_SPAN, far_colours, 0.92)
	for m: ShaderMaterial in users:
		m.set_shader_parameter("clouds_near", near_tex)
		m.set_shader_parameter("clouds_far", far_tex)
		m.set_shader_parameter("spans", Vector4(deg_to_rad(NEAR_SPAN.x), deg_to_rad(NEAR_SPAN.y),
			deg_to_rad(FAR_SPAN.x), deg_to_rad(FAR_SPAN.y)))


static func _paint(parent: Node, size: Vector2i, list: Array, span: Vector2, colours: Dictionary, solid: float) -> Texture2D:
	var viewport := SubViewport.new()
	viewport.size = size
	viewport.disable_3d = true
	viewport.transparent_bg = true
	viewport.render_target_update_mode = SubViewport.UPDATE_ONCE
	var rect := ColorRect.new()
	rect.size = size
	var mat := ShaderMaterial.new()
	mat.shader = BAKE
	var packed := PackedVector4Array()
	for c: Array in list.slice(0, 64):
		packed.append(Vector4(deg_to_rad(c[0]), deg_to_rad(c[1]), deg_to_rad(c[2]), deg_to_rad(c[3])))
	mat.set_shader_parameter("count", packed.size())
	packed.resize(64)
	mat.set_shader_parameter("clouds", packed)
	mat.set_shader_parameter("span", Vector2(deg_to_rad(span.x), deg_to_rad(span.y)))
	mat.set_shader_parameter("solid", solid)
	for k in colours:
		mat.set_shader_parameter(k, colours[k])
	rect.material = mat
	viewport.add_child(rect)
	parent.add_child(viewport)
	return viewport.get_texture()
