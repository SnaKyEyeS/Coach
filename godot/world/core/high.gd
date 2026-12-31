extends RefCounted
## What the "high" level adds to a built world: a real sun shadow and, with the
## Forward+ renderer, lit air. The worlds are painted (unshaded), so a shader
## gets a lit twin whose light() gives back exactly its own colour in the sun
## and a tinted one in shadow: the palette is the world's, unchanged.

const LIGHT := """
uniform vec3 sun_shade = vec3(0.6, 0.68, 0.8);
uniform float sun_foot = 1.0; // light left at the foot of a thing; 1: no contact shade

void light() {
	if (LIGHT_IS_DIRECTIONAL) {
		float sun_at = mix(sun_foot, 1.0, smoothstep(0.0, FOOT, sun_height));
		DIFFUSE_LIGHT += mix(sun_shade, vec3(1.0), ATTENUATION) * sun_at;
	}
}
"""
## Painted light that is not a surface: left as it is, and casts nothing.
const AIR := ["blend_add", "blend_mix", "depth_draw_never"]
## m: a mesh of planted things lower than this casts nothing. Grass and flowers
## by the hundred thousand are most of the shadow pass and little of the shadow.
const TALL := 1.2
## m, in the mesh's own measure: how far up the contact shade fades out.
const FOOT := 0.45

static var _twins := {}  ## Shader -> its lit twin, or null
static var _sharp := false  ## the engine's shadow settings are ours


## The lit twin of a painted shader; null if it takes no shadow.
static func lit(shader: Shader) -> Shader:
	if not _twins.has(shader):
		_twins[shader] = _twin(shader)
	return _twins[shader]


static func _twin(shader: Shader) -> Shader:
	var code := shader.code
	var at := code.find("render_mode")
	if at < 0:
		return null
	var mode := code.substr(at, code.find(";", at) - at)
	if not mode.contains("unshaded") or AIR.any(func(m: String) -> bool: return mode.contains(m)):
		return null
	code = code.replace(mode, mode.replace("unshaded", "ambient_light_disabled, specular_disabled"))
	# The height above the mesh's own origin, before anything moves the vertex.
	var declare := "\nvarying float sun_height;\n"
	var body := code.find("{", code.find("void vertex()")) if code.contains("void vertex()") else -1
	if body >= 0:
		code = code.insert(body + 1, "\n\tsun_height = VERTEX.y;")
	else:
		declare += "void vertex() {\n\tsun_height = VERTEX.y;\n}\n"
	code = code.insert(code.find(";", code.find("render_mode")) + 1, declare)
	# A shader made here has no path: its includes are named from the root.
	var include := RegEx.create_from_string("#include \"([^\"]+)\"")
	var dir := shader.resource_path.get_base_dir()
	for found: RegExMatch in include.search_all(code):
		var path := found.get_string(1)
		if path.is_relative_path():
			code = code.replace(found.get_string(), "#include \"%s\"" % dir.path_join(path).simplify_path())
	# In the shadow pass the camera is the sun's: the plants still size
	# themselves by the rider's eye.
	# Only the vertex stage runs for the sun, and only it has the name.
	var from := code.find("void vertex()")
	if from >= 0:
		var to := code.find("\n}", from)
		code = code.substr(0, from) + code.substr(from, to - from).replace("CAMERA_POSITION_WORLD",
			"MAIN_CAM_INV_VIEW_MATRIX[3].xyz") + code.substr(to)
	var twin := Shader.new()
	twin.code = code + LIGHT.replace("FOOT", str(FOOT))
	return twin


## Gives every painted surface under `content` its lit twin and lets it cast.
## `look` is the world's: the colours, linear, that a shadow multiplies by,
## "shade" on the ground and what stands on it, "leaf_shade" on the planted
## things, whose own painting already carries most of their shade. Painted
## shadows (a world's shade map) stay: the real ones reach less far and fall
## from a higher sun, and High must not lose what Medium shows.
## `foot` is the light left where a planted thing meets the ground (1: all).
static func sunlit(content: Node, look: Dictionary, foot := 1.0) -> void:
	var shade: Color = look.get("shade", Color(0.55, 0.66, 0.82))
	var leaves: Color = look.get("leaf_shade", Color(0.62, 0.7, 0.8))
	var done := {}
	for node: Node in content.find_children("*", "GeometryInstance3D", true, false):
		var materials: Array[Material] = []
		var mesh: Mesh = null
		if node is MultiMeshInstance3D and node.multimesh:
			mesh = node.multimesh.mesh
		elif node is MeshInstance3D:
			mesh = node.mesh
		var over: Material = (node as GeometryInstance3D).material_override
		if over:
			materials.append(over)
		elif mesh:
			for i in mesh.get_surface_count():
				materials.append(mesh.surface_get_material(i))
		var casts := false
		for material: Material in materials:
			var m := material as ShaderMaterial
			if not m or not m.shader:
				continue
			if done.has(m):
				casts = casts or done[m]
				continue
			var twin := lit(m.shader)
			if twin:
				m.shader = twin
				var tint := leaves if node is MultiMeshInstance3D else shade
				m.set_shader_parameter("sun_shade", Vector3(tint.r, tint.g, tint.b))
				if node is MultiMeshInstance3D:
					m.set_shader_parameter("sun_foot", foot)
			done[m] = twin != null
			casts = casts or done[m]
		if node is MultiMeshInstance3D and mesh and mesh.get_aabb().size.y < TALL:
			casts = false
		(node as GeometryInstance3D).cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_DOUBLE_SIDED \
			if casts else GeometryInstance3D.SHADOW_CASTING_SETTING_OFF


## The sun's shadow map: two splits, soft, out to "reach" metres. The painted
## shaders only ask this light where its shadows fall, so it may stand higher
## than the painted sun ("elevation", degrees, at least): a low one lays every
## hedge's shadow across the road and the lane loses its sunshine. The atlas and
## its filter belong to the whole engine, so `sharp(false)` puts them back.
static func sun(light: DirectionalLight3D, to_sun: Vector3, look: Dictionary) -> void:
	var flat := Vector2(to_sun.x, to_sun.z).normalized()
	var up := maxf(asin(to_sun.y), deg_to_rad(look.get("elevation", 55.0)))
	light.basis = Basis.looking_at(-Vector3(flat.x * cos(up), sin(up), flat.y * cos(up)))
	var reach: float = look.get("reach", 50.0)
	light.shadow_enabled = true
	light.directional_shadow_mode = DirectionalLight3D.SHADOW_PARALLEL_2_SPLITS
	light.directional_shadow_max_distance = reach
	light.shadow_bias = 0.04
	light.shadow_normal_bias = 1.2


static func sharp(on: bool, soft := false) -> void:
	if not on and not _sharp:
		return
	_sharp = on
	var size: int = 2048 if on else ProjectSettings.get_setting("rendering/lights_and_shadows/directional_shadow/size", 4096)
	var filter: int = (RenderingServer.SHADOW_QUALITY_SOFT_HIGH if soft else RenderingServer.SHADOW_QUALITY_SOFT_LOW) if on else ProjectSettings.get_setting(
		"rendering/lights_and_shadows/directional_shadow/soft_shadow_filter_quality", RenderingServer.SHADOW_QUALITY_SOFT_LOW)
	RenderingServer.directional_shadow_atlas_set_size(size, true)
	RenderingServer.directional_soft_shadow_filter_set_quality(filter)


## Haze that the sun lights where the leaves let it through (Forward+ only).
## Returns its density under a full canopy, for `breathe`, or 0 without it. A
## world asks for more or less with "air": {"density", "colour", "sun"}.
static func air(env: Environment, light: DirectionalLight3D, look: Dictionary) -> float:
	if RenderingServer.get_current_rendering_method() != "forward_plus":
		return 0.0
	env.volumetric_fog_albedo = look.get("colour", Color("#e8f0c8"))
	env.volumetric_fog_anisotropy = 0.6
	env.volumetric_fog_length = 90.0
	env.volumetric_fog_ambient_inject = 0.0
	env.volumetric_fog_sky_affect = 0.0
	light.light_volumetric_fog_energy = look.get("sun", 2.5)
	return look.get("density", 0.012)


## The haze hangs under the leaves: in the open it would only grey the far
## country, so it comes and goes with the canopy (0 to 1) over the rider, at
## once when `delta` is 0.
static func breathe(env: Environment, density: float, canopy: float, delta: float) -> void:
	var goal := density * smoothstep(0.2, 0.8, canopy)
	var now := env.volumetric_fog_density if env.volumetric_fog_enabled else 0.0
	now = goal if delta <= 0.0 else lerpf(now, goal, 1.0 - exp(-delta * 0.7))
	env.volumetric_fog_enabled = now > 0.0005
	if env.volumetric_fog_enabled:
		env.volumetric_fog_density = now
