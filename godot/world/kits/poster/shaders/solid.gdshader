shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Everything solid: the vertex colour in one of four flat tones, chosen by how
// the face is turned to the painted light. COLOR.a below 0.99: how much it
// moves in the wind. UV.x names the drawing: 2 rock (beds and joints near the
// eye), 10-40 and 40-70 flat leaf shapes turned to the eye (see Kit.flat).
// INSTANCE_CUSTOM.r: a little brighter or darker.
#include "poster.gdshaderinc"
#include "../../../core/shaders/noise.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 light_tint : source_color = vec3(1.0, 0.97, 0.9);
uniform vec3 shade_tint : source_color = vec3(0.79, 0.73, 0.8);
uniform vec3 deep_tint : source_color = vec3(0.66, 0.57, 0.69);
uniform float high = 1.1;
uniform float sway = 0.04;
uniform float dim = 0.0;
uniform float fade_near = 1.0;  // 0 for things that must not shrink at the eye
// For meshes without vertex colours (the rider).
uniform vec3 albedo : source_color = vec3(1.0);

varying vec3 wp;
varying vec3 wn;
varying float vary;
varying float drawn;

void vertex() {
	drawn = UV.x;
	if (UV.x > 5.0) {
		bool front = UV.x > 25.0;
		float across = UV.x - (front ? 40.0 : 10.0);
		vec3 size = vec3(length(MODEL_MATRIX[0].xyz), length(MODEL_MATRIX[1].xyz), length(MODEL_MATRIX[2].xyz));
		vec3 at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
		vec3 to = normalize(CAMERA_POSITION_WORLD - at);
		vec3 right = normalize(INV_VIEW_MATRIX[0].xyz);
		vec3 w = at + right * across * size.x + vec3(0.0, UV.y * size.y, 0.0) + to * (front ? 0.08 * size.x : 0.0);
		VERTEX = (transpose(mat3(MODEL_MATRIX)) * (w - MODEL_MATRIX[3].xyz)) / (size * size);
	}
	if (fade_near > 0.5) {
		VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
	}
	vec3 p = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float w = (COLOR.a < 0.99 ? COLOR.a : 0.0) * sway;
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
	if (drawn > 5.0) {
		col *= light_tint;
	} else if (d > 0.6) {
		col *= light_tint * high;
	} else if (d > 0.18) {
		col *= light_tint;
	} else if (d > -0.3) {
		col *= shade_tint;
	} else {
		col *= deep_tint;
	}
	if (drawn > 1.5 && drawn < 2.5) {
		// A second scale of drawing for rock beside the road: thin beds that
		// wander and dip, paler seams, and broken joints leaning across them.
		float near = 1.0 - smoothstep(30.0, 75.0, distance(wp, CAMERA_POSITION_WORLD));
		if (near > 0.0) {
			float y = wp.y + 0.09 * (wp.x + wp.z) + 0.9 * vnoise(wp.xz * 0.11) + 0.2 * vnoise(wp.xz * 0.7);
			float bed = y / 0.8 + vnoise(vec2(floor(y / 2.3), 3.0)) * 0.7;
			float w = fwidth(y / 0.8) + 0.001;
			float line = 1.0 - smoothstep(0.08, 0.08 + w, fract(bed));
			col *= 1.0 - 0.27 * line * near * step(0.3, vnoise(wp.xz * 0.45 + floor(bed)));
			col *= 1.0 + 0.13 * near * step(0.82, vnoise(vec2(floor(bed) * 7.3, floor((wp.x + wp.z) * 0.12))));
			float q = (wp.x - wp.z * 0.8) * 0.85 + wp.y * 0.3;
			float row = floor(y / 2.3);
			float joint = 1.0 - smoothstep(0.025, 0.025 + fwidth(q), abs(fract(q) - 0.5));
			col *= 1.0 - 0.32 * near * joint * step(0.66, hash21(vec2(floor(q), row)));
		}
	}
	col *= 1.0 - 0.55 * dim;
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
