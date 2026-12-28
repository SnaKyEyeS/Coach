shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The distant hill lines: their haze is painted, not computed, so that each
// layer separates from the next.

uniform vec3 near_colour : source_color;
uniform vec3 haze : source_color;
uniform float amount = 0.5;
uniform float mist = 0.5;

void fragment() {
	// COLOR.r: 0 at the foot, 1 at the crest. COLOR.g: patches of wood.
	float foot = (1.0 - smoothstep(0.55, 0.97, COLOR.r)) * mist;
	vec3 col = mix(near_colour, haze, clamp(amount + foot, 0.0, 1.0));
	col *= 1.0 - smoothstep(0.1, 0.3, COLOR.g) * smoothstep(0.93, 0.96, COLOR.r) * 0.10 * (1.0 - amount);
	ALBEDO = col;
}
