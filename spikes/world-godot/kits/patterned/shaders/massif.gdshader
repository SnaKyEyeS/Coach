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
		// One river of ice: a shaded flank, two dark lines of stones riding
		// it lengthwise, and broken ground only at its two steps.
		col = UV.x > 0.25 + 0.08 * sin(UV.y * 0.006) ? shade : lit;
		float wander = 0.07 * sin(UV.y * 0.0047) + 0.03 * sin(UV.y * 0.013);
		float across = fwidth(UV.x) + 1e-4;
		float line = max(1.0 - smoothstep(0.025, 0.025 + across, abs(UV.x - wander + 0.18)),
			1.0 - smoothstep(0.018, 0.018 + across, abs(UV.x - wander * 1.4 - 0.22)));
		col = mix(col, ray, line * 0.85 * (1.0 - smoothstep(0.1, 0.4, across)));
		float falls = max(1.0 - smoothstep(60.0, 110.0, abs(UV.y - 330.0)), 1.0 - smoothstep(60.0, 130.0, abs(UV.y - 900.0)));
		vec2 g = vec2(UV.x * 7.0, UV.y / 55.0);
		float w = fwidth(g.y) + 1e-4;
		float serac = step(0.55, hash21(floor(g + vec2(0.0, floor(g.x) * 0.5)))) * step(abs(fract(g.x) - 0.5), 0.3);
		col = mix(col, ray, serac * step(fract(g.y + floor(g.x) * 0.5), 0.3) * falls * (1.0 - smoothstep(0.25, 0.7, w)));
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
