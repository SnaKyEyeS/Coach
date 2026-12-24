// The patterned manner's shared light and air. Flat colour, then drawn marks:
// stitches, arcs, rays and threads that fade into their ground colour when
// they get finer than the picture can hold.
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 light_dir = vec3(0.6, 0.3, -0.7);
uniform vec3 haze_colour : source_color = vec3(0.35, 0.5, 0.53);
uniform vec3 glow_colour : source_color = vec3(0.75, 0.74, 0.54);
uniform float haze_near = 60.0;
uniform float haze_far = 2600.0;
uniform float haze_max = 0.8;
uniform float mist_top = 70.0;
uniform float mist_amount = 0.35;
// The hour's own colour over everything, where a world lets the light advance.
uniform vec3 light_tint : source_color = vec3(1.0);
// The air away from the sun, where a world gives it a hue of its own (alpha).
uniform vec4 away_air : source_color = vec4(0.0);

// Vertex colours arrive as written; uniforms marked source_color are linear.
vec3 linear_of(vec3 srgb) {
	return pow(max(srgb, vec3(0.0)), vec3(2.2));
}

// How much of a mark with this phase (in periods) survives at this pixel size.
float drawable(float phase) {
	return 1.0 - smoothstep(0.25, 0.7, fwidth(phase));
}

// 1 on the first `duty` of every period, edges antialiased.
float stripe(float phase, float duty) {
	float w = fwidth(phase) + 1e-4;
	float f = fract(phase);
	float on = smoothstep(0.0, w, f) * (1.0 - smoothstep(duty, duty + w, f));
	return mix(duty, on, drawable(phase));
}

vec3 haze(vec3 col, vec3 wp, vec3 eye) {
	vec3 to = wp - eye;
	float d = length(to);
	float f = smoothstep(haze_near, haze_far, d) * haze_max;
	float low = (1.0 - smoothstep(0.0, mist_top, wp.y)) * smoothstep(120.0, 500.0, d) * mist_amount;
	float toward = max(dot(normalize(to.xz), normalize(light_dir.xz)), 0.0);
	vec3 air = mix(haze_colour, glow_colour, toward * toward * toward * 0.7);
	float away = max(-dot(normalize(to.xz), normalize(light_dir.xz)), 0.0);
	air = mix(air, away_air.rgb, away_air.a * smoothstep(0.0, 0.7, away));
	return mix(col * light_tint, air, clamp(f + low, 0.0, 0.92));
}
