shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A warm earth-red road crossed by pale bands and two wandering threads; seen
// from far off it turns to gold. UV = (m across, m along).
#include "patterned.gdshaderinc"

uniform vec3 surface : source_color;
uniform vec3 surface_2 : source_color;
uniform vec3 thread : source_color;
uniform vec3 far_gold : source_color;

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float x = UV.x;
	float s = UV.y;
	vec3 col = mix(surface, surface_2, smoothstep(0.35, 0.65, vnoise(vec2(x * 0.3, s * 0.035))));
	// Broad bands every 24 m: the climb's measure.
	col = mix(col, thread, stripe(s / 24.0, 0.05) * 0.5);
	float wander = 0.11 * sin(s * 0.55) + 0.06 * sin(s * 0.21 + 1.0);
	float two = max(1.0 - smoothstep(0.03, 0.03 + fwidth(x), abs(x - 0.55 - wander)),
			1.0 - smoothstep(0.03, 0.03 + fwidth(x), abs(x + 0.55 + wander)));
	col = mix(col, thread, two * 0.55);
	col = mix(col, thread, smoothstep(1.34, 1.34 + fwidth(x), abs(x)) * (1.0 - smoothstep(1.43, 1.43 + fwidth(x), abs(x))) * 0.8);
	float far = smoothstep(45.0, 220.0, distance(wp, CAMERA_POSITION_WORLD));
	col = mix(col, far_gold, far * 0.85);
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
