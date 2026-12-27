shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The church on the horizon: its own haze, set from how far it still is.

uniform vec3 albedo : source_color;
uniform vec3 haze_colour : source_color;
uniform float haze = 0.8;
uniform vec3 to_sun;
uniform vec3 light_tint : source_color = vec3(1.0);

varying vec3 normal;

void vertex() {
	normal = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
}

void fragment() {
	float lit = smoothstep(-0.1, 0.4, abs(dot(normalize(normal), to_sun)));
	ALBEDO = mix(albedo * mix(vec3(0.68, 0.7, 0.82), vec3(1.05), lit), haze_colour, haze) * light_tint;
}
