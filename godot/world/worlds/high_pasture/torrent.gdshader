shader_type spatial;
render_mode unshaded, cull_disabled;
// Meltwater running over stones. UV = (across -1..1, m down the bed).

#include "../../core/shaders/noise.gdshaderinc"
#include "../../kits/paintedsky/shaders/weather.gdshaderinc"

uniform vec3 deep : source_color;
uniform vec3 milk : source_color;
uniform vec3 foam : source_color;

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float ax = abs(UV.x) + (vnoise(vec2(UV.y * 0.6, UV.x)) - 0.5) * 0.45;
	if (ax > 0.92) {
		discard;
	}
	vec3 c = mix(deep, milk, smoothstep(0.2, 0.9, ax));
	float run = vnoise(vec2(UV.x * 5.0, UV.y * 0.9 - TIME * 2.4));
	float white = smoothstep(0.62, 0.72, run * 0.75 + vnoise(vec2(UV.x * 11.0, UV.y * 2.3 - TIME * 4.0)) * 0.25);
	c = mix(c, foam, white);
	ALBEDO = mix(c, weathered(c, cloud_shadow(world.xz, TIME)), 0.6);
}
