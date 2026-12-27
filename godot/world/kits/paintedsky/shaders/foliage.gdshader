shader_type spatial;
render_mode unshaded, cull_disabled;
// Grass, reeds, willow shoots, poplar leaves: every leaf is geometry, one brush
// dab each. Vertex colour: r place on the ramp, g random, a how much it bends.
// INSTANCE_CUSTOM: x tone of the plant.

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 c0 : source_color;
uniform vec3 c1 : source_color;
uniform vec3 c2 : source_color;
uniform vec3 c3 : source_color;
uniform float sway = 0.1;

varying vec3 tone;
varying float shadow;

void vertex() {
	vec3 w = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec2 push = gust(w.xz, TIME) * sway * COLOR.a;
	float len = max(length(MODEL_MATRIX[0].xyz), 0.001);
	VERTEX += (vec4(push.x, 0.0, push.y, 0.0) * MODEL_MATRIX).xyz / (len * len);
	float t = clamp(COLOR.r + (INSTANCE_CUSTOM.x - 0.5) * 0.8 + (COLOR.g - 0.5) * 0.22, 0.0, 1.0) * 3.0;
	tone = vec3(t);
	shadow = cloud_shadow(w.xz, TIME);
	VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
}

void fragment() {
	float t = tone.x;
	vec3 c = mix(c0, c1, clamp(t, 0.0, 1.0));
	c = mix(c, c2, clamp(t - 1.0, 0.0, 1.0));
	c = mix(c, c3, clamp(t - 2.0, 0.0, 1.0));
	ALBEDO = weathered(c, shadow);
}
