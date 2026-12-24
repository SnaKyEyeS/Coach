shader_type spatial;
render_mode unshaded, cull_disabled;
// Birds: a flock circles above its anchor. Vertex colour a = how far out on a
// wing. INSTANCE_CUSTOM: x phase, y radius / 100, z height jitter.

uniform vec3 albedo : source_color;

void vertex() {
	float phase = INSTANCE_CUSTOM.x * 6.283;
	float a = TIME * 0.11 + phase * 0.12 + INSTANCE_CUSTOM.y;
	float radius = 24.0 + INSTANCE_CUSTOM.y * 9.0;
	vec3 dir = vec3(-sin(a), 0.0, cos(a));
	vec3 side = vec3(dir.z, 0.0, -dir.x);
	vec3 p = VERTEX;
	p.y += sin(TIME * 7.0 + phase * 5.0) * 0.45 * COLOR.a;
	VERTEX = side * p.x + vec3(0.0, p.y, 0.0) - dir * p.z + vec3(cos(a), 0.0, sin(a)) * radius;
	VERTEX.y += sin(TIME * 0.4 + phase) * 2.0 + INSTANCE_CUSTOM.z * 7.0;
}

void fragment() {
	ALBEDO = albedo;
}
