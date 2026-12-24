shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A forest floor, kept calm: two close darks, pools of light where the boughs
// part, and small fans of grass only near the road. COLOR.g how near the road.
#include "patterned.gdshaderinc"

uniform vec3 ground : source_color;
uniform vec3 moss : source_color;
uniform vec3 pool : source_color;
uniform vec3 line : source_color;

varying vec3 wp;
varying float near_road;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	near_road = COLOR.g;
}

void fragment() {
	vec3 col = vnoise(wp.xz / 14.0) > 0.55 ? moss : ground;
	float light = vnoise(wp.xz / vec2(17.0, 9.0) + 3.0) * 0.75 + vnoise(wp.xz / 3.5) * 0.25;
	float w = fwidth(light) + 0.004;
	col = mix(col, mix(col, pool, 0.45), smoothstep(0.63 - w, 0.63 + w, light));
	col = mix(col, pool, smoothstep(0.74 - w, 0.74 + w, light));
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
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
