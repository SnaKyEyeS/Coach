shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Everything solid: the vertex colour in one of four flat tones, chosen by how
// the face is turned to the painted light. COLOR.a: how much it moves in the
// wind. INSTANCE_CUSTOM: r a little brighter or darker; g and a, the distances
// (km) between which this instance is drawn, 0 for no limit; b > 0 makes it
// shrink away at the far end instead of being swapped for another.
#include "res://kits/poster/shaders/poster.gdshaderinc"

uniform vec3 light_tint : source_color = vec3(1.0, 0.97, 0.9);
uniform vec3 shade_tint : source_color = vec3(0.79, 0.73, 0.8);
uniform vec3 deep_tint : source_color = vec3(0.66, 0.57, 0.69);
uniform float high = 1.1;
uniform float sway = 0.04;
uniform float dim = 0.0;
// For meshes without vertex colours (the rider).
uniform vec3 albedo : source_color = vec3(1.0);

varying vec3 wp;
varying vec3 wn;
varying float vary;

void vertex() {
	// Per instance, so that no whole cell of plants changes at once.
	float away = distance(CAMERA_POSITION_WORLD, MODEL_MATRIX[3].xyz) * 0.001;
	if (INSTANCE_CUSTOM.a > 0.0) {
		float keep = INSTANCE_CUSTOM.b > 0.0 ? 1.0 - smoothstep(INSTANCE_CUSTOM.a * 0.72, INSTANCE_CUSTOM.a, away)
				: step(away, INSTANCE_CUSTOM.a);
		VERTEX *= keep;
	}
	if (INSTANCE_CUSTOM.g > 0.0) {
		VERTEX *= step(INSTANCE_CUSTOM.g, away);
	}
	vec3 p = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float w = COLOR.a * sway;
	VERTEX.x += w * sin(TIME * 1.7 + p.x * 0.9 + p.z * 0.6);
	VERTEX.z += w * cos(TIME * 1.3 + p.z * 0.8);
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = mat3(MODEL_MATRIX) * NORMAL;
	vary = INSTANCE_CUSTOM.r > 0.0 ? 0.82 + 0.36 * INSTANCE_CUSTOM.r : 1.0;
}

void fragment() {
	vec3 n = normalize(wn) * (FRONT_FACING ? 1.0 : -1.0);
	float d = dot(n, normalize(light_dir));
	vec3 col = linear_of(COLOR.rgb) * albedo * vary;
	if (d > 0.6) {
		col *= light_tint * high;
	} else if (d > 0.18) {
		col *= light_tint;
	} else if (d > -0.3) {
		col *= shade_tint;
	} else {
		col *= deep_tint;
	}
	col *= 1.0 - 0.55 * dim;
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
