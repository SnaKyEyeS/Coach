shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Everything that stands. Vertex colour in two flat tones by the painted
// light; COLOR.a: movement in the wind. UV.x names the drawn pattern:
// 0 none, 1 stitches on the sunny side of a fir, 2 beds on rock, 3 a lit
// window (no light or air on it), 4 tufts and blades (no tone change), 5 bark
// of a great trunk, 6 the fringe of a bough.
#include "patterned.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 stitch : source_color = vec3(0.79, 0.66, 0.31);
uniform float sway = 0.05;
uniform vec3 albedo : source_color = vec3(1.0);
uniform float fade_near = 1.0;  // 0 for things that must not shrink at the eye

varying vec3 wp;
varying vec3 wn;
varying vec3 lp;
varying float tone;

void vertex() {
	lp = VERTEX;
	if (fade_near > 0.5) {
		VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
	}
	vec3 p = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float w = COLOR.a * sway;
	VERTEX.x += w * sin(TIME * 1.3 + p.x * 0.7 + p.z * 0.5);
	VERTEX.z += w * cos(TIME * 1.1 + p.z * 0.6);
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = mat3(MODEL_MATRIX) * NORMAL;
	tone = INSTANCE_CUSTOM.r > 0.0 ? 0.86 + 0.28 * INSTANCE_CUSTOM.r : 1.0;
}

void fragment() {
	int kind = int(UV.x + 0.5);
	vec3 col = linear_of(COLOR.rgb) * albedo * tone;
	float d = dot(normalize(wn) * (FRONT_FACING ? 1.0 : -1.0), normalize(light_dir));
	if (kind == 3) {
		ALBEDO = col;
	} else {
		if (kind != 4) {
			col *= d > 0.25 ? vec3(1.25, 1.18, 1.0) : d > -0.3 ? vec3(1.0) : vec3(0.72, 0.75, 0.86);
		}
		if (kind == 1 && d > -0.1) {
			float around = atan(lp.z, lp.x) * 9.0;
			float row = lp.y * 38.0 - around * 0.45;
			float mark = stripe(row, 0.2) * stripe(around + lp.y * 3.0, 0.42);
			col = mix(col, stitch, mark * (d > 0.25 ? 0.75 : 0.35) * drawable(row * 0.7));
		} else if (kind == 5) {
			// Long threads up the trunk, broken, brightest towards the sun.
			float around = atan(lp.z, lp.x) * 4.5 + 0.13 * sin(lp.y * 0.6);
			float thread = stripe(around, 0.14);
			float cut = step(0.3, vnoise(vec2(floor(around) * 7.3, lp.y * 0.35)));
			col = mix(col, stitch, thread * cut * (d > 0.25 ? 0.6 : d > -0.3 ? 0.28 : 0.08));
		} else if (kind == 6 && d > -0.5) {
			float across = (lp.x + lp.z) * 2.6;
			float mark = stripe(across, 0.18) * step(0.35, vnoise(vec2(floor(across), lp.y * 0.9)));
			col = mix(col, stitch, mark * (d > 0.25 ? 0.7 : 0.38));
		} else if (kind == 2) {
			float bed = lp.y * 5.0 + 0.3 * sin(lp.x * 5.0 + lp.z * 4.0);
			col = mix(col, col * 1.6 + vec3(0.015), stripe(bed, 0.11) * drawable(bed) * 0.45);
		}
		ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
	}
}
