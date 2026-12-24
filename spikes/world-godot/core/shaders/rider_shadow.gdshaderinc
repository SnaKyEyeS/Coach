// The rider's shadow: the meshes of rider and bicycle drawn a second time,
// laid flat on the road away from the sun. Flat colour and a hard edge; the
// stencil lets each pixel be darkened once, however many parts cover it.
// A kit's own shadow shader declares `shader_type spatial;`, includes this and
// writes only fragment(), from shadow_colour, shadow_strength and shadow_at.

render_mode unshaded, world_vertex_coords, cull_disabled, depth_draw_never, fog_disabled;
stencil_mode read, write, compare_not_equal, 1;

uniform vec3 shadow_colour : source_color = vec3(0.05, 0.08, 0.1);
uniform float shadow_strength = 0.5;
uniform float shadow_wobble = 0.0; // metres, for a painted edge

// Set by core every frame.
uniform vec3 shadow_sun = vec3(0.0, 1.0, 0.0); // towards it, never low
uniform vec3 shadow_origin;
uniform vec3 shadow_up = vec3(0.0, 1.0, 0.0);
uniform float shadow_amount = 1.0;

varying vec3 shadow_at; // on the road, for patterns

void vertex() {
	float height = dot(VERTEX - shadow_origin, shadow_up);
	VERTEX -= shadow_sun * (height / dot(shadow_sun, shadow_up));
	VERTEX += shadow_up * 0.02; // clear of the road's crown
	VERTEX.xz += shadow_wobble * vec2(sin(VERTEX.z * 23.0 + VERTEX.x * 11.0), sin(VERTEX.x * 19.0 - VERTEX.z * 13.0));
	NORMAL = shadow_up;
	shadow_at = VERTEX;
}
