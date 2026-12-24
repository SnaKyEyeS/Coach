shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled, blend_mix, depth_draw_never;
// The rider's flat shadow: a hard-edged ellipse.
uniform vec3 colour : source_color = vec3(0.1, 0.08, 0.16);
uniform float strength = 0.4;

void fragment() {
	vec2 p = UV * 2.0 - 1.0;
	float r = length(p);
	ALBEDO = colour;
	ALPHA = strength * (1.0 - smoothstep(0.95 - fwidth(r), 0.95 + fwidth(r), r));
}
