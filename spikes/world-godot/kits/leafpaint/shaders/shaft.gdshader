shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_disabled, fog_disabled, shadows_disabled;
// A beam of low light between the trunks: a quad turned about its own axis to
// face the camera. UV.x across, UV.y from the canopy down.

uniform vec3 colour : source_color = vec3(1.0, 0.8, 0.5);
uniform float strength = 0.1;

varying float seed;

void vertex() {
	vec3 origin = MODEL_MATRIX[3].xyz;
	vec3 axis = normalize(MODEL_MATRIX[1].xyz);
	float len = length(MODEL_MATRIX[1].xyz);
	float width = length(MODEL_MATRIX[0].xyz);
	vec3 centre = origin + axis * VERTEX.y * len;
	vec3 side = normalize(cross(axis, centre - CAMERA_POSITION_WORLD));
	vec3 world = centre + side * VERTEX.x * width;
	seed = fract(sin(dot(origin.xz, vec2(12.9898, 78.233))) * 43758.5453);
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(world, 1.0);
	VERTEX = (VIEW_MATRIX * vec4(world, 1.0)).xyz;
}

void fragment() {
	float across = pow(max(1.0 - abs(UV.x * 2.0 - 1.0), 0.0), 2.0);
	float along = smoothstep(0.0, 0.3, UV.y) * smoothstep(1.0, 0.55, UV.y);
	float near = smoothstep(4.0, 16.0, -VERTEX.z) * (1.0 - smoothstep(60.0, 110.0, -VERTEX.z));
	float flicker = 0.75 + 0.25 * sin(TIME * 0.6 + seed * 30.0);
	ALBEDO = colour * across * along * near * flicker * strength * (0.4 + seed);
}
