shader_type spatial;
render_mode unshaded, cull_back, fog_disabled;
// Far mountains in the patterned manner: two flat tones, fans of gold rays
// running down from the summits, hatched ice. UV.x > -9 marks the overlays of
// kits/mountains/massif.gd (ice: -1..1 across, m along).
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 lit : source_color;
uniform vec3 shade : source_color;
uniform vec3 foot_colour : source_color;
uniform vec3 ray : source_color;
uniform vec3 light_dir = vec3(0.8, 0.3, 0.2);
uniform float foot_low = 80.0;
uniform float foot_high = 900.0;
uniform float air = 0.12;
uniform float rays = 0.0;  // strength of the fans
uniform float ray_low = 500.0;
uniform float ray_high = 1700.0;
uniform bool ice = false;

varying vec3 wp;
varying vec3 wn;
varying vec3 lp;

void vertex() {
	lp = VERTEX;
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
	if (UV.x > -9.0) {
		VERTEX += normalize(CAMERA_POSITION_WORLD - wp) * (ice ? 75.0 : 45.0);
	}
}

void fragment() {
	float d = dot(normalize(wn), normalize(light_dir));
	vec3 col = d > 0.12 ? lit : shade;
	if (ice) {
		col = UV.x > 0.3 ? shade : lit;
		float y = UV.y - (1.0 - UV.x * UV.x) * 80.0;
		// Crevasses: thin broken arcs, bowed down the tongue.
		float row = y / 85.0;
		float w = fwidth(row) + 1e-4;
		float on = 1.0 - smoothstep(0.09, 0.09 + w, abs(fract(row) - 0.5));
		float broken = step(0.42, hash21(vec2(floor(row), floor(UV.x * 2.5 + floor(row) * 0.37))));
		col = mix(col, ray, on * broken * step(60.0, y) * (1.0 - smoothstep(0.55, 0.75, abs(UV.x)))
			* (1.0 - smoothstep(0.25, 0.7, w)) * 0.75);
		if (abs(UV.x) > 0.84) {
			col = shade * 0.7;
		}
	} else if (rays > 0.0) {
		float around = atan(lp.x, lp.z) * 17.0;
		float w = fwidth(around) + 1e-4;
		float on = 1.0 - smoothstep(0.05, 0.05 + w, abs(fract(around) - 0.5));
		float zone = smoothstep(ray_low, ray_low + 500.0, lp.y) * (1.0 - smoothstep(ray_high - 200.0, ray_high, lp.y));
		float length_of = step(lp.y, ray_high - 500.0 * hash21(vec2(floor(around), 3.0)));
		col = mix(col, ray, on * zone * length_of * rays * (1.0 - smoothstep(0.2, 0.6, w)));
	}
	col = mix(col, foot_colour, air);
	col = mix(col, foot_colour, 1.0 - smoothstep(foot_low, foot_high, wp.y));
	ALBEDO = col;
}
