shader_type spatial;
render_mode unshaded;
// Distant trees and hedges: soft rounded masses, lit from the sun's side, with
// a broken painted tone so that they do not read as balls.
// INSTANCE_CUSTOM: r tone, g warm or cool.

#include "../../../core/shaders/noise.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 c0 : source_color;
uniform vec3 c1 : source_color;
uniform vec3 c2 : source_color;
uniform vec3 c3 : source_color;
uniform vec3 c4 : source_color;
uniform vec3 c5 : source_color;
uniform vec3 to_sun;

varying float tone;
varying float warmth;
varying vec3 world;

void vertex() {
	VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 n = normalize(MODEL_NORMAL_MATRIX * NORMAL);
	tone = INSTANCE_CUSTOM.r + dot(n, to_sun) * 0.24 + n.y * 0.18 - 0.1;
	warmth = INSTANCE_CUSTOM.g;
}

void fragment() {
	float dabs = vnoise(world.xz * 0.9 + world.y * 0.8) - 0.5 + (vnoise(world.zx * 2.3 + world.y * 2.0) - 0.5) * 0.6;
	float t = clamp(tone + dabs * 0.42, 0.0, 1.0) * 5.0;
	int i = int(t);
	vec3 ramp[6] = vec3[6](c0, c1, c2, c3, c4, c5);
	ALBEDO = mix(ramp[i], ramp[min(i + 1, 5)], smoothstep(0.3, 0.7, fract(t)))
		* mix(vec3(0.9, 1.0, 1.1), vec3(1.08, 1.0, 0.9), warmth);
}
