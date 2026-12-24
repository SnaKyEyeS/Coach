shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The mountainside as a tapestry: level lines woven across the slopes, fans of
// short grass arcs, diamonds on the scree. COLOR.r woodness.
#include "patterned.gdshaderinc"

uniform vec3 valley : source_color;
uniform vec3 slope : source_color;
uniform vec3 high : source_color;
uniform vec3 wood : source_color;
uniform vec3 line : source_color;
uniform vec3 scree : source_color;
uniform vec3 sunlit : source_color;
uniform float scree_from = 330.0;

varying vec3 wp;
varying vec3 wn;
varying float woodness;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
	woodness = COLOR.r;
}

void fragment() {
	vec3 n = normalize(wn);
	float patchy = vnoise(wp.xz * 0.011);
	float h = wp.y + 26.0 * (vnoise(wp.xz * 0.008) - 0.5);
	vec3 col = mix(valley, slope, smoothstep(20.0, 90.0, h));
	col = mix(col, high, smoothstep(220.0, 380.0, h));
	col = mix(col, wood, woodness * 0.7);
	col *= patchy > 0.56 ? 1.13 : patchy < 0.4 ? 0.88 : 1.0;
	float lit = dot(n, normalize(light_dir));
	col *= lit > 0.45 ? vec3(1.16, 1.12, 1.0) : lit > 0.1 ? vec3(1.0) : vec3(0.8, 0.82, 0.92);

	float far = length(wp - CAMERA_POSITION_WORLD);

	// The first sun on the crests that face it.
	float crest = smoothstep(430.0, 640.0, h + 90.0 * (vnoise(wp.xz * 0.004) - 0.5))
		* smoothstep(120.0, 420.0, far);
	col = mix(col, sunlit, crest * smoothstep(0.25, 0.65, lit) * 0.42);

	// Rock bands across the steep flanks, in broken lengths.
	float bed = (wp.y + 22.0 * vnoise(wp.xz * 0.006)) / 47.0;
	float crag = smoothstep(0.1, 0.2, 1.0 - n.y) * step(0.46, vnoise(wp.xz * 0.012 + 7.0));
	float face = stripe(bed, 0.22);
	col = mix(col, scree * (lit > 0.1 ? 0.8 : 0.5), crag * face * smoothstep(40.0, 120.0, far) * 0.6);

	// Level lines, as the threads of the weave: near and middle distance only.
	float level = (wp.y + 11.0 * vnoise(wp.xz * 0.022)) / 15.0;
	float steepness = clamp((1.0 - n.y) * 8.0, 0.0, 1.0);
	float broken = step(0.38, vnoise(wp.xz * 0.035));
	col = mix(col, line, stripe(level, 0.055) * steepness * broken * 0.6 * drawable(level * 1.6)
		* (1.0 - smoothstep(250.0, 900.0, far)));

	// Fans of grass arcs.
	vec2 cell = wp.xz / 2.6;
	vec2 id = floor(cell);
	vec2 q = fract(cell) - 0.5 - 0.3 * (vec2(hash21(id), hash21(id + 17.0)) - 0.5);
	float arc = 1.0 - smoothstep(0.025, 0.025 + fwidth(cell.x), abs(length(q + vec2(0.0, -0.2)) - 0.3));
	arc *= step(q.y, 0.02) * step(0.35, hash21(id + 3.0));
	col = mix(col, line * 1.15, arc * drawable(cell.x * 2.0) * drawable(cell.y * 2.0) * (1.0 - woodness) * 0.8);

	// Scree: splinters of stone, strewn high up in broad tongues.
	float stony = smoothstep(scree_from, scree_from + 60.0, h) * smoothstep(0.52, 0.62, vnoise(wp.xz * vec2(0.02, 0.006)));
	if (stony > 0.0 && far < 420.0) {
		vec2 g = wp.xz / 1.9;
		vec2 gid = floor(g);
		float size = hash21(gid + 5.0);
		vec2 r = fract(g) - 0.5 - 0.5 * (vec2(hash21(gid), hash21(gid + 29.0)) - 0.5);
		float turn = hash21(gid + 11.0) * 6.283;
		r = mat2(vec2(cos(turn), sin(turn)), vec2(-sin(turn), cos(turn))) * r;
		float shape = max(abs(r.x) * 0.9 + r.y * 0.55, -r.y);
		float mark = (1.0 - smoothstep(0.02, 0.02 + fwidth(g.x), shape - 0.2 * size)) * step(0.45, size);
		col = mix(col, scree, stony * mark * drawable(g.x) * (1.0 - smoothstep(200.0, 420.0, far)) * 0.6);
	}
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
