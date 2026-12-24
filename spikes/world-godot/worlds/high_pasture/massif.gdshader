shader_type spatial;
render_mode unshaded, fog_disabled;
// The peaks as painted planes: a warm lit side and a cool shaded one, strokes
// running down the rock, haze gathering at the foot. kind: 0 rock with its snow, 1 (unused),
// 2 ice, 3 moraine and scree.

#include "../../core/shaders/noise.gdshaderinc"

uniform vec3 light_tint : source_color = vec3(1.0);

uniform vec3 lit_colour : source_color;
uniform vec3 shade_colour : source_color;
uniform vec3 haze_colour : source_color;
uniform vec3 to_sun;
uniform int kind = 0;
uniform vec3 snow_lit : source_color;
uniform vec3 snow_shade : source_color;
uniform float snow_line = 1e6;

varying vec3 world;
varying vec3 normal;
varying vec2 uv;

void vertex() {
	normal = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	uv = UV;
	// Overlays are drawn a little towards the eye, clear of the flank.
	if (UV.x > -9.0) {
		VERTEX += normalize((inverse(MODEL_MATRIX) * vec4(CAMERA_POSITION_WORLD, 1.0)).xyz - VERTEX) * 14.0;
	}
}

void fragment() {
	if (kind == 4) {
		discard;
	}
	float h = world.y;
	float across = (world.x + world.z * 0.73);
	// Long strokes down the fall of the face.
	float down = vnoise(vec2(across * 0.035 + h * 0.012, h * 0.006)) - 0.5;
	float fine = vnoise(vec2(across * 0.12 + h * 0.05, h * 0.02 + 7.0)) - 0.5;
	// Buttresses and gullies too small for the mesh.
	vec3 n = normalize(normal);
	n = normalize(n + vec3(vnoise(vec2(across * 0.016, h * 0.009)) - 0.5, 0.0,
			vnoise(vec2(across * 0.016 + 31.0, h * 0.009)) - 0.5) * 0.9);
	float lit = smoothstep(-0.25, 0.55, dot(n, to_sun) + down * 0.5 + fine * 0.5);
	vec3 c = mix(mix(shade_colour, lit_colour, 0.2), lit_colour, lit);
	c *= 1.0 + down * 0.16 + fine * 0.14;
	if (kind == 0) {
		// Snow lies above a ragged line, in streaks down the gullies.
		float edge = (h - snow_line) / 130.0 + down * 1.5 + fine * 0.7 + (n.y - 0.6) * 1.2;
		float cover = smoothstep(-0.12, 0.12, edge);
		c = mix(c, mix(snow_shade, snow_lit, lit) * (1.0 + fine * 0.08), cover);
		// Ledges catch a little below it.
		float ledge = smoothstep(0.34, 0.4, fine + down * 0.4) * smoothstep(-1.6, -0.2, edge);
		// Bands of rock lying across the face.
		c *= 1.0 + (vnoise(vec2(across * 0.004, h * 0.035 + down * 2.0)) - 0.5) * 0.3 * (1.0 - cover);
		c = mix(c, mix(snow_shade, snow_lit, lit), ledge * (1.0 - cover) * 0.8);
	}
	if (kind == 2) {
		// Crevasses: broken blue arcs across the flow.
		float arc = fract(uv.y / 46.0 + uv.x * uv.x * 0.7 + vnoise(vec2(uv.x * 5.0, uv.y * 0.02)) * 0.6);
		float broken = step(0.45, vnoise(vec2(uv.x * 4.0, uv.y * 0.05 + 3.0)));
		c = mix(c, vec3(0.3, 0.48, 0.58), smoothstep(0.78, 0.86, arc) * broken * 0.6);
	}
	float far = smoothstep(900.0, 7000.0, length(world - CAMERA_POSITION_WORLD));
	float low = smoothstep(380.0, 40.0, h) * smoothstep(1400.0, 3800.0, length(world - CAMERA_POSITION_WORLD));
	ALBEDO = mix(c, haze_colour, clamp(far * 0.55 + low * 0.45, 0.0, 0.85)) * light_tint;
}
