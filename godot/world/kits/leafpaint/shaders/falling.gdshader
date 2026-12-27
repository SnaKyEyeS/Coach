shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A few leaves drifting down around the camera.

uniform vec3 colour : source_color;

void vertex() {
	vec3 seed = MODEL_MATRIX[3].xyz;
	vec3 box = vec3(24.0, 6.0, 24.0);
	vec3 p = seed + vec3(sin(TIME * 0.9 + seed.z), 0.0, cos(TIME * 0.7 + seed.x)) * 0.7;
	p.y -= TIME * (0.35 + fract(seed.x) * 0.25);
	vec3 eye = CAMERA_POSITION_WORLD;
	p = mod(p - eye + box * 0.5, box) - box * 0.5 + eye;
	float a = TIME * 2.0 + seed.x * 4.0;
	vec3 right = vec3(cos(a), sin(a * 1.3) * 0.6, sin(a)) * 0.07;
	vec3 up = vec3(-sin(a), 0.5, cos(a)) * 0.035;
	float near = smoothstep(2.5, 4.0, distance(p, eye));
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(p + (right * VERTEX.x + up * VERTEX.y) * near, 1.0);
}

void fragment() {
	if (length((UV - 0.5) * 2.0) > 1.0) discard;
	ALBEDO = colour;
}
