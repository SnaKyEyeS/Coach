shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A forest floor, kept calm: two close darks, pools of light where the boughs
// part, and small fans of grass only near the road. COLOR.g how near the road.
#include "patterned.gdshaderinc"

// Eight stretches of floor round the origin: where each ends, as a bearing
// from `first`, and its colours (linear).
uniform float first = 0.0;
uniform float ends[8];
uniform vec3 grounds[8];
uniform vec3 mosses[8];
uniform vec3 pools[8];
uniform int sunny = 1;  // the stretch that lies open, with flowers in it
uniform vec3 line : source_color;

varying vec3 wp;
varying float near_road;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	near_road = COLOR.g;
}

void fragment() {
	// Ragged borders: the bearing wanders with the ground.
	float at = mod(atan(wp.z, wp.x) - first + 0.02 * (vnoise(wp.xz / 23.0) - 0.5), TAU);
	int zone = 0;
	while (zone < 7 && at > ends[zone]) {
		zone++;
	}
	vec3 ground = grounds[zone];
	vec3 moss = mosses[zone];
	vec3 pool = pools[zone];
	float open = zone == sunny ? 1.0 : 0.0;
	vec3 col = vnoise(wp.xz / 14.0) > 0.55 ? moss : ground;
	float light = vnoise(wp.xz / vec2(17.0, 9.0) + 3.0) * 0.75 + vnoise(wp.xz / 3.5) * 0.25;
	float w = fwidth(light) + 0.004;
	col = mix(col, mix(col, pool, 0.45), smoothstep(0.63 - w - 0.22 * open, 0.63 + w - 0.22 * open, light));
	col = mix(col, pool, smoothstep(0.74 - w - 0.22 * open, 0.74 + w - 0.22 * open, light));
	col = mix(col, moss * 1.15, near_road * 0.5);

	float far = distance(wp, CAMERA_POSITION_WORLD);
	if (far < 70.0) {
		vec2 cell = wp.xz / 2.1;
		vec2 id = floor(cell);
		vec2 q = fract(cell) - 0.5 - 0.3 * (vec2(hash21(id), hash21(id + 17.0)) - 0.5);
		float arc = 1.0 - smoothstep(0.022, 0.022 + fwidth(cell.x), abs(length(q + vec2(0.0, -0.2)) - 0.3));
		arc *= step(q.y, 0.02) * step(0.55, hash21(id + 3.0));
		col = mix(col, line, arc * drawable(cell.x * 2.0) * drawable(cell.y * 2.0) * 0.7 * (1.0 - smoothstep(45.0, 70.0, far)));
	}
	if (open > 0.0 && far < 90.0) {
		// Flower heads in drifts, gold and coral.
		vec2 g = wp.xz / 0.55;
		float keep = step(0.8, hash21(floor(g))) * step(0.55, vnoise(wp.xz / 6.0));
		float dot_ = 1.0 - smoothstep(0.2, 0.2 + fwidth(g.x), length(fract(g) - 0.5));
		vec3 head = vnoise(wp.xz / 19.0) > 0.5 ? vec3(0.83, 0.6, 0.12) : vec3(0.72, 0.21, 0.11);
		col = mix(col, head, keep * dot_ * drawable(g.x) * (1.0 - smoothstep(60.0, 90.0, far)));
	}
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
