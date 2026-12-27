shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_never, fog_disabled;
// A cloud that drifts among the summits: a card turned to the eye, painted from
// noise. INSTANCE: its own seed in COLOR of the mesh is unused; `seed` per node.

#include "../../core/shaders/noise.gdshaderinc"

uniform vec3 light_tint : source_color = vec3(1.0);

uniform vec3 lit : source_color;
uniform vec3 shaded : source_color;
instance uniform float seed = 0.0;

void vertex() {
	vec3 centre = MODEL_MATRIX[3].xyz;
	vec3 to = CAMERA_POSITION_WORLD - centre;
	vec3 side = normalize(vec3(to.z, 0.0, -to.x));
	vec3 size = vec3(length(MODEL_MATRIX[0].xyz), length(MODEL_MATRIX[1].xyz), 1.0);
	vec3 w = centre + side * VERTEX.x * size.x + vec3(0.0, VERTEX.y * size.y, 0.0);
	POSITION = PROJECTION_MATRIX * VIEW_MATRIX * vec4(w, 1.0);
}

void fragment() {
	vec2 q = (UV - 0.5) * 2.0;
	q.y = -q.y;
	vec2 at = q * vec2(3.4, 2.0) + seed * 17.0 + vec2(TIME * 0.015, 0.0);
	float n = vnoise(at) * 0.55 + vnoise(at * 2.7 + TIME * 0.02) * 0.3 + vnoise(at * 7.0) * 0.15;
	// Heaped above, flat beneath.
	float body = 1.0 - length(q * vec2(1.0, q.y > 0.0 ? 1.1 : 2.1));
	float a = smoothstep(0.02, 0.3, body + (n - 0.55) * 1.1);
	if (a <= 0.01) {
		discard;
	}
	float light = smoothstep(-0.35, 0.45, q.y - q.x * 0.3 + (n - 0.5) * 1.2);
	ALBEDO = mix(shaded, lit, light) * light_tint;
	ALPHA = a * 0.95;
}
