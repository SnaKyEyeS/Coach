shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Far mountains (kits/mountains): flat faces lit from one side, brush strokes
// down the fall of the rock, arcs of crevasses on the ice, haze at the foot.

#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 lit : source_color;
uniform vec3 shade : source_color;
uniform vec3 stroke : source_color;
uniform vec3 haze : source_color;
uniform vec3 light_dir;
uniform float foot_low = 200.0;
uniform float foot_high = 800.0;
uniform float air = 0.12;
uniform bool ice = false;

varying vec3 world;
varying vec3 face;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	face = normalize(MODEL_NORMAL_MATRIX * NORMAL);
}

void fragment() {
	float facing = dot(normalize(face), light_dir);
	vec3 col = mix(shade, lit, smoothstep(0.12, 0.3, facing));
	if (ice) {
		float arc = fract((UV.y + (1.0 - UV.x * UV.x) * 55.0 + vnoise(UV * vec2(2.0, 0.02)) * 30.0) / 62.0);
		col = mix(col, stroke, step(0.78, arc) * step(abs(UV.x), 0.8) * step(0.35, vnoise(vec2(UV.x * 3.0, UV.y * 0.03))));
		col = mix(col, stroke, step(0.9, abs(UV.x)) * 0.5);
	} else {
		// Strokes running downhill.
		vec2 q = vec2(world.x + world.z * 0.6 + world.y * 0.35, world.y);
		float s = vnoise(q * vec2(0.045, 0.006));
		col = mix(col, stroke, step(0.72, s) * 0.45);
	}
	float foot = 1.0 - smoothstep(foot_low, foot_high, world.y);
	ALBEDO = mix(col, haze, clamp(air + foot * 0.75, 0.0, 1.0));
}
