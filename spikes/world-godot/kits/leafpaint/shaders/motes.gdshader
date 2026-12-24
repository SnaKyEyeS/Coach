shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_disabled, fog_disabled;
// Specks in the air around the camera: pollen, seeds, fireflies. Each instance
// keeps its place in the world and wraps round a box that follows the eye.

uniform vec3 colour : source_color;
uniform float size = 0.025;

varying float fade;

void vertex() {
	vec3 seed = MODEL_MATRIX[3].xyz;
	vec3 box = vec3(30.0, 6.0, 30.0);
	vec3 p = seed + vec3(sin(TIME * 0.3 + seed.z), sin(TIME * 0.5 + seed.x) * 0.5, cos(TIME * 0.27 + seed.x)) * 0.8;
	p.y -= TIME * 0.08;
	vec3 eye = CAMERA_POSITION_WORLD;
	p = mod(p - eye + box * 0.5, box) - box * 0.5 + eye;
	float d = distance(p, eye);
	fade = smoothstep(2.0, 5.0, d) * (1.0 - smoothstep(10.0, 15.0, d)) * (0.6 + 0.4 * sin(TIME * 2.0 + seed.x * 3.0));
	fade *= 1.0 - smoothstep(-0.3, 0.5, p.y - eye.y);  // none against the sky
	vec3 right = INV_VIEW_MATRIX[0].xyz;
	vec3 up = INV_VIEW_MATRIX[1].xyz;
	vec3 world = p + (right * VERTEX.x + up * VERTEX.y) * size;
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(world, 1.0);
}

void fragment() {
	float r = length(UV - 0.5) * 2.0;
	ALBEDO = colour * fade * (1.0 - smoothstep(0.4, 1.0, r));
}
