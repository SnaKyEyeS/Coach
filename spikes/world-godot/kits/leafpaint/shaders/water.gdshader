shader_type spatial;
render_mode unshaded;

#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 deep : source_color;
uniform vec3 sky : source_color;

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	// UV.x is 0 and 1 at the banks, where the trees darken the water.
	float bank = 1.0 - smoothstep(0.05, 0.32, min(UV.x, 1.0 - UV.x) + (vnoise(world.xz * 0.6) - 0.5) * 0.2);
	float stroke = smoothstep(0.55, 0.6, vnoise(vec2(world.x * 0.14 + TIME * 0.12, world.z * 0.9)));
	float glint = smoothstep(0.74, 0.78, vnoise(vec2(world.x * 0.4 - TIME * 0.3, world.z * 2.0)));
	vec3 c = mix(sky, deep, max(bank * 0.9, stroke * 0.5));
	ALBEDO = mix(c, vec3(1.0, 0.98, 0.85), glint * (1.0 - bank) * 0.6);
}
