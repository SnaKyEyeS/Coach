shader_type spatial;
render_mode unshaded, fog_disabled;
// Rolling farmland as a printed poster: long fields in flat colours, furrows
// ruled along them, dark headlands between, a darker band beside the road.
// COLOR.r woodness, COLOR.g how near the road.
#include "poster.gdshaderinc"
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 field_a : source_color;
uniform vec3 field_b : source_color;
uniform vec3 field_c : source_color;
uniform vec3 field_d : source_color;
uniform vec3 field_e : source_color;
uniform vec3 hedge : source_color;
uniform vec3 meadow : source_color;
uniform vec3 meadow_2 : source_color;
uniform vec3 wood : source_color;
uniform vec3 lit_tint : source_color = vec3(1.0, 0.95, 0.85);
uniform vec3 shade_tint : source_color = vec3(0.75, 0.66, 0.78);

varying vec3 wp;
varying vec3 wn;
varying float woodness;
varying float near_road;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
	woodness = COLOR.r;
	near_road = COLOR.g;
}

void fragment() {
	vec3 n = normalize(wn);
	// Blocks of strips, each block turned its own way.
	vec2 p = wp.xz + 34.0 * vec2(vnoise(wp.xz / 190.0), vnoise(wp.zx / 170.0));
	vec2 block = floor(p / 340.0);
	float turn = hash21(block) * 3.1416;
	mat2 r = mat2(vec2(cos(turn), sin(turn)), vec2(-sin(turn), cos(turn)));
	vec2 q = r * (p - (block + 0.5) * 340.0);
	float row = floor(q.y / 66.0);
	vec2 cell = vec2(floor(q.x / 230.0 + hash21(vec2(row, block.x))), row);
	float pick = hash21(cell + block * 7.0);
	vec3 col = pick < 0.24 ? field_a : pick < 0.44 ? field_b : pick < 0.62 ? field_c : pick < 0.76 ? field_d
		: pick < 0.9 ? field_e : meadow;
	float aa = max(fwidth(p.x) + fwidth(p.y), 0.01);
	// Furrows, only in some fields and only while the eye can part them.
	float ruled = step(0.3, hash21(cell + 11.0));
	float phase = q.y / (3.0 + 2.0 * floor(hash21(cell + 5.0) * 3.0));
	float w = fwidth(phase) + 0.001;
	float line = 1.0 - smoothstep(0.16, 0.16 + w, abs(fract(phase) - 0.5));
	col *= 1.0 - 0.17 * line * ruled * (1.0 - smoothstep(0.2, 0.55, w));
	// Headlands between strips and between blocks.
	float fx = fract(q.x / 230.0 + hash21(vec2(row, block.x)));
	float edge = min(min(fract(q.y / 66.0), 1.0 - fract(q.y / 66.0)) * 66.0, min(fx, 1.0 - fx) * 230.0);
	vec2 b = fract(p / 340.0);
	edge = min(edge, min(min(b.x, 1.0 - b.x), min(b.y, 1.0 - b.y)) * 340.0);
	col = mix(hedge, col, clamp((edge - 1.4) / aa + 0.5, 0.0, 1.0));
	if (woodness > 0.45 + 0.2 * vnoise(wp.xz / 23.0)) {
		col = wood;
	}
	// The road runs through pasture, ragged where it meets the fields.
	float verge = near_road + 0.45 * (vnoise(wp.xz / 6.5) - 0.5);
	if (verge > 0.66) {
		col = vnoise(wp.xz / 19.0 + 4.0) > 0.55 ? meadow_2 : meadow;
	}
	float d = dot(n, normalize(light_dir));
	col *= d > 0.5 ? lit_tint : d > 0.36 ? vec3(1.0) : shade_tint;
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
