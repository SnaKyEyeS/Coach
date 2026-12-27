// Shared by the flat-poster worlds: stepped tones from a painted light, and
// distance shown as flat veils of the air's colour.

uniform vec3 light_dir = vec3(0.7, 0.6, 0.35);
uniform vec3 haze_colour : source_color = vec3(0.55, 0.62, 0.66);
uniform float haze_near = 120.0;
uniform float haze_far = 3600.0;
uniform float haze_max = 0.8;
uniform vec3 mist_colour : source_color = vec3(0.62, 0.62, 0.68);
uniform float mist_amount = 0.35;
uniform float mist_top = 60.0;

vec3 linear_of(vec3 c) {
	return pow(c, vec3(2.2));
}

vec3 haze(vec3 col, vec3 wp, vec3 eye) {
	float d = distance(wp, eye);
	float a = clamp((d - haze_near) / (haze_far - haze_near), 0.0, 1.0);
	col = mix(col, haze_colour, pow(a, 0.75) * haze_max);
	float low = (1.0 - smoothstep(0.0, mist_top, wp.y)) * smoothstep(350.0, 2200.0, d);
	return mix(col, mist_colour, low * mist_amount);
}
