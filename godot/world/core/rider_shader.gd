class_name RiderShader
extends RefCounted
## The riders of a field are drawn in the world's own manner: its shader for the
## rider, and for his shadow, with a few lines added that place each part of
## each rider and colour it from a data texture (one row a rider, see riders.gd
## for the layout). One material serves them all, so any number of riders is one
## draw call for each level of detail.

const WIDTH := 72  ## texels in a row
const COLOURS := 60  ## after three for each of the 20 parts
const SHADOW_AT := 70  ## origin.xyz, amount
const SHADOW_UP := 71  ## up.xyz, how much of the rider shows

static var _twins := {}  ## [Shader, shadow] -> Shader

const PARTS := """
uniform highp sampler2D rider_data : filter_nearest, repeat_disable;

vec3 rider_place(int row, int part, vec3 p, float w) {
	vec4 at = vec4(p, w);
	return vec3(dot(texelFetch(rider_data, ivec2(part * 3, row), 0), at),
		dot(texelFetch(rider_data, ivec2(part * 3 + 1, row), 0), at),
		dot(texelFetch(rider_data, ivec2(part * 3 + 2, row), 0), at));
}
"""

const BODY := """
uniform float rider_rim_base = 0.0;
varying flat int rider_row;
varying flat int rider_slot;
varying vec3 rider_rest;

vec3 rider_paint(int row, int slot, vec3 rest) {
	vec3 colour = texelFetch(rider_data, ivec2(COLOURS + slot, row), 0).rgb;
	if (slot != JERSEY) {
		return colour;
	}
	// Up the back from the hips (0) to the neck (1), and across it.
	float up = dot(rest - vec3(0.0, 1.075, 0.165), vec3(0.0, 0.497, -0.868)) / 0.57;
	int pattern = int(texelFetch(rider_data, ivec2(COLOURS + JERSEY, row), 0).a + 0.5);
	bool other = (pattern == 1 && up > 0.4 && up < 0.66) || (pattern == 2 && abs(rest.x) < 0.042)
		|| (pattern == 3 && rest.x < 0.0) || (pattern == 5 && up > 0.64);
	return other ? texelFetch(rider_data, ivec2(COLOURS + ACCENT, row), 0).rgb : colour;
}
"""

const BODY_VERTEX := """
	rider_row = int(INSTANCE_CUSTOM.x + 0.5);
	rider_slot = int(UV2.x + 0.5);
	rider_rest = VERTEX;
	VERTEX = rider_place(rider_row, int(UV2.y + 0.5), VERTEX, 1.0);
	NORMAL = rider_place(rider_row, int(UV2.y + 0.5), NORMAL, 0.0);
"""

## A rider on his way out, or in, is thinned by a fine screen for a moment.
const BODY_FRAGMENT := """
	float rider_shows = texelFetch(rider_data, ivec2(SHADOW_UP, rider_row), 0).a;
	if (rider_shows < 1.0 && fract(52.9829189 * fract(dot(FRAGCOORD.xy, vec2(0.06711056, 0.00583715)))) >= rider_shows) {
		discard;
	}
	vec3 rider_albedo = rider_paint(rider_row, rider_slot, rider_rest);
	float rider_rim = rider_slot == SHORTS || rider_slot == BLACK ? 0.0 : rider_rim_base;
"""

const SHADOW_VERTEX := """
	int rider = int(INSTANCE_CUSTOM.x + 0.5);
	vec3 rest = (inverse(MODEL_MATRIX) * vec4(VERTEX, 1.0)).xyz;
	VERTEX = (MODEL_MATRIX * vec4(rider_place(rider, int(UV2.y + 0.5), rest, 1.0), 1.0)).xyz;
	vec4 ground = texelFetch(rider_data, ivec2(SHADOW_AT, rider), 0);
	shadow_origin = ground.xyz;
	shadow_amount = ground.a;
	shadow_up = texelFetch(rider_data, ivec2(SHADOW_UP, rider), 0).xyz;
"""


## The rider's shader for a field: `albedo` and `rim` become each rider's own.
static func body(shader: Shader) -> Shader:
	var key := [shader, false]
	if not _twins.has(key):
		var code := _flatten(shader.code, shader.resource_path.get_base_dir())
		code = _replace(code, "uniform\\s+vec3\\s+albedo\\b[^;]*;", "#define albedo rider_albedo")
		code = _replace(code, "uniform\\s+float\\s+rim\\b[^;]*;", "#define rim rider_rim")
		# Drawings that stick to the thing keep to where the part was built.
		code = _replace(code, "\\b(local|lp) = VERTEX;", "$1 = rider_rest;")
		code = _into(code, "vertex", BODY_VERTEX)
		code = _into(code, "fragment", _named(BODY_FRAGMENT))
		_twins[key] = _made(_after_mode(code, PARTS + _named(BODY)))
	return _twins[key]


## The shadow's shader for a field: where the road is, and how much of the
## shadow shows, are each rider's own.
static func shadow(shader: Shader) -> Shader:
	var key := [shader, true]
	if not _twins.has(key):
		var code := _flatten(shader.code, shader.resource_path.get_base_dir())
		for name: String in ["shadow_origin", "shadow_up", "shadow_amount"]:
			var kind := "float" if name == "shadow_amount" else "vec3"
			code = _replace(code, "uniform\\s+%s\\s+%s\\b[^;]*;" % [kind, name], "varying flat %s %s;" % [kind, name])
		code = _into(code, "vertex", _named(SHADOW_VERTEX))
		_twins[key] = _made(_after_mode(code, PARTS))
	return _twins[key]


static func _made(code: String) -> Shader:
	var shader := Shader.new()
	shader.code = code
	return shader


static func _named(code: String) -> String:
	var names := {"COLOURS": COLOURS, "SHADOW_AT": SHADOW_AT, "SHADOW_UP": SHADOW_UP}
	for slot: String in RiderLooks.Slot:
		names[slot] = RiderLooks.Slot[slot]
	for name: String in names:
		code = _replace(code, "\\b%s\\b" % name, str(names[name]))
	return code


## A shader made here has no path, so its includes are written out.
static func _flatten(code: String, dir: String) -> String:
	var include := RegEx.create_from_string("#include \"([^\"]+)\"")
	var found := include.search(code)
	while found:
		var path := found.get_string(1)
		if path.is_relative_path():
			path = dir.path_join(path).simplify_path()
		var inner := _flatten((load(path) as ShaderInclude).code, path.get_base_dir())
		code = code.substr(0, found.get_start()) + inner + code.substr(found.get_end())
		found = include.search(code)
	return code


static func _replace(code: String, pattern: String, with: String) -> String:
	return RegEx.create_from_string(pattern).sub(code, with, true)


## `lines` first in the body of `function`.
static func _into(code: String, function: String, lines: String) -> String:
	var found := RegEx.create_from_string("void\\s+%s\\s*\\(\\s*\\)\\s*\\{" % function).search(code)
	assert(found, "no %s() in a rider's shader" % function)
	return code.insert(found.get_end(), lines)


## `declarations` right after the render modes.
static func _after_mode(code: String, declarations: String) -> String:
	var at := code.find("shader_type")
	var mode := code.find("render_mode", at)
	at = code.find(";", mode if mode >= 0 else at)
	var stencil := code.find("stencil_mode", at)
	if stencil >= 0:
		at = code.find(";", stencil)
	return code.insert(at + 1, "\n" + declarations)
