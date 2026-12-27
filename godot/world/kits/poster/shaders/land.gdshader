shader_type spatial;
render_mode unshaded, fog_disabled;
// The land behind everything: a patchwork of fields on the valley floor,
// meadow in two greens above it, woods where COLOR.r says so, rock where it is
// steep. All edges hard.
#include "poster.gdshaderinc"
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 field_a : source_color;
uniform vec3 field_b : source_color;
uniform vec3 field_c : source_color;
uniform vec3 field_d : source_color;
uniform vec3 hedge : source_color;
uniform vec3 meadow : source_color;
uniform vec3 meadow_2 : source_color;
uniform vec3 forest : source_color;
uniform vec3 rock : source_color;
uniform vec3 rock_2 : source_color;
uniform vec3 shade_tint : source_color = vec3(0.79, 0.76, 0.83);
uniform float floor_start = 3600.0;
uniform float floor_rise = 0.02;

varying vec3 wp;
varying vec3 wn;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
}

void fragment() {
	vec3 n = normalize(wn);
	float wobble = vnoise(wp.xz / 46.0) * 0.65 + vnoise(wp.xz / 13.0) * 0.35;
	float patchy = vnoise(wp.xz / 88.0 + 17.0) * 0.7 + vnoise(wp.xz / 31.0) * 0.3;
	vec3 col = patchy > 0.53 ? meadow_2 : meadow;
	float above = wp.y - max(0.0, -wp.z - floor_start) * floor_rise;
	if (above < 7.0 + 5.0 * wobble) {
		// Fields: long strips in blocks, the blocks turned a little.
		vec2 q = mat2(vec2(0.92, 0.39), vec2(-0.39, 0.92)) * (wp.xz + vec2(vnoise(wp.xz / 150.0), vnoise(wp.zx / 130.0)) * 30.0);
		float row = floor(q.y / 72.0);
		float x = q.x / 58.0 + hash21(vec2(row, 3.0));
		vec2 cell = vec2(floor(x), row);
		float pick = hash21(cell);
		col = pick < 0.22 ? field_a : pick < 0.4 ? field_b : pick < 0.54 ? field_c : pick < 0.82 ? field_d : meadow;
		float edge = min(min(fract(x), 1.0 - fract(x)) * 58.0, min(fract(q.y / 72.0), 1.0 - fract(q.y / 72.0)) * 72.0);
		float aa = fwidth(q.x) + fwidth(q.y);
		col = mix(hedge, col, clamp((edge - 1.6) / max(aa, 0.01) + 0.5, 0.0, 1.0));
	} else {
		// Mown swaths and grazed patches, so that a meadow is drawn, not filled.
		float swath = (wp.x * 0.55 + wp.z * 0.32 + 34.0 * vnoise(wp.xz / 120.0)) / 13.0;
		if (vnoise(wp.xz / 75.0 + 5.0) > 0.52 && fract(swath) < 0.42 && n.y > 0.8) {
			col *= 1.13;
		}
		if (COLOR.r > 0.45 + 0.25 * wobble) {
			col = forest;
		}
		// Steep ground is rock all over: a noisy edge there breaks into stripes.
		if (n.y + (wobble - 0.5) * 0.06 < 0.64) {
			col = patchy > 0.6 ? rock_2 : rock;
		}
	}
	float d = dot(n, normalize(light_dir));
	if (d < 0.34 + (patchy - 0.5) * 0.12) {
		col *= shade_tint;
	}
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
