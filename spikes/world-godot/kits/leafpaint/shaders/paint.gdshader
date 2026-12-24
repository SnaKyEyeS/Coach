shader_type spatial;
render_mode unshaded, cull_disabled;
// Solid things, painted in two tones with a warm edge on the sunlit side.

#include "../../../core/shaders/noise.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 albedo : source_color;
uniform vec3 shade : source_color = vec3(0.55, 0.6, 0.7);
uniform vec3 rim_colour : source_color = vec3(1.0, 0.95, 0.75);
uniform vec3 to_sun;
uniform float rim = 0.0;
uniform float streaks = 0.0;
uniform float vertex_shade = 0.0;
uniform float dapple = 0.0;  // set each frame for the rider
uniform float near_shrink = 0.0;  // small plants: gone at the eye, whole from here

varying vec3 world;
varying vec3 world_normal;

void vertex() {
	VERTEX *= lod_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
	if (near_shrink > 0.0) {
		VERTEX *= smoothstep(1.0, near_shrink, distance(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD));
	}
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_normal = normalize(MODEL_NORMAL_MATRIX * NORMAL);
}

void fragment() {
	vec3 n = normalize(world_normal);
	float facing = dot(n, to_sun);
	vec3 c = albedo * mix(vec3(1.0), COLOR.rgb, vertex_shade);
	c *= mix(shade, vec3(1.0), smoothstep(-0.05, 0.2, facing));
	if (streaks > 0.0) {
		float u = UV.x * 31.0;
		float stripe = smoothstep(0.7, 0.95, sin(u + sin(UV.y * 8.0 + u * 0.4)));
		c = mix(c, rim_colour * 0.45, stripe * streaks);
	}
	if (rim > 0.0) {
		float edge = 1.0 - abs(dot(normalize(NORMAL), VIEW));
		c = mix(c, rim_colour, step(0.62, edge) * smoothstep(-0.2, 0.3, facing) * rim);
	}
	if (dapple > 0.0) {
		float spot = smoothstep(0.56, 0.62, vnoise(world.xz * 3.0 + world.y * 4.0 + TIME * 0.2));
		c *= 1.0 + spot * dapple * 0.9 - dapple * 0.2;
	}
	ALBEDO = c;
}
