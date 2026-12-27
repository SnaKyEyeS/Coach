shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A distant line of hills: one flat colour, paler towards its foot.

uniform vec3 colour : source_color;
uniform vec3 foot : source_color;
uniform float foot_low = -10.0;
uniform float foot_high = 90.0;

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	ALBEDO = mix(colour, foot, 1.0 - smoothstep(foot_low, foot_high, wp.y));
}
