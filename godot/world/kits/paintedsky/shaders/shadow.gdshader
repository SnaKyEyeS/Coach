shader_type spatial;
render_mode unshaded, depth_draw_never, cull_disabled, fog_disabled;
// The rider's soft contact shadow.

uniform vec3 colour : source_color;
uniform float strength = 0.5;

void fragment() {
	ALBEDO = colour;
	ALPHA = strength * (1.0 - smoothstep(0.3, 1.0, length((UV - 0.5) * 2.0)));
}
