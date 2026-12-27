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
uniform float sun_down_to = 430.0;  // how far down the flanks the first sun has come
uniform vec3 pasture : source_color = vec3(0.25, 0.36, 0.22);
uniform vec3 snow : source_color = vec3(0.82, 0.8, 0.64);
uniform float snow_from = 100000.0;
// East of this line (world x) the morning is already on the land: warmer
// slopes, and a chequer of meadows on the level ground.
uniform float east_from = 1e9;
uniform vec3 east_grass : source_color = vec3(0.33, 0.43, 0.27);
uniform vec3 east_gold : source_color = vec3(0.6, 0.5, 0.27);
uniform vec3 east_rose : source_color = vec3(0.5, 0.33, 0.3);

varying vec3 wp;
varying vec3 wn;
varying float woodness;
// The broad noises, too slow to need a value per pixel: tone patches, height
// wobble, the sunlit crests, where crags and scree lie.
varying vec4 broad;
varying float rise;
varying float stones;
varying vec3 shapes;  // gully run, pasture, snowdrift
varying float east;  // how far the morning has come here

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
	woodness = COLOR.r;
	broad = vec4(vnoise(wp.xz * 0.011), vnoise(wp.xz * 0.008), vnoise(wp.xz * 0.004), vnoise(wp.xz * 0.012 + 7.0));
	rise = vnoise(wp.xz * 0.006);
	stones = vnoise(wp.xz * vec2(0.02, 0.006));
	shapes = vec3(vnoise(vec2(wp.x / 62.0 + 2.2 * vnoise(wp.xz / 140.0), wp.y / 230.0)),
		vnoise(wp.xz / vec2(120.0, 55.0) + 3.0), vnoise(wp.xz / vec2(38.0, 70.0) + 9.0) + 0.35 * vnoise(wp.xz / 11.0));
	east = smoothstep(east_from, east_from + 350.0, wp.x);
	if (east_from < 1e8) {
		// And over the col, and along the floor towards home.
		east = max(east, smoothstep(-200.0, 100.0, wp.x) * (1.0 - smoothstep(-1400.0, -1300.0, wp.z)));
		east = max(east, smoothstep(80.0, 260.0, wp.x) * smoothstep(1100.0, 1500.0, wp.z));
	}
}

void fragment() {
	vec3 n = normalize(wn);
	float patchy = broad.x;
	float h = wp.y + 26.0 * (broad.y - 0.5);
	vec3 col = mix(valley, slope, smoothstep(20.0, 90.0, h));
	col = mix(col, high, smoothstep(220.0, 380.0, h));
	col = mix(col, wood, woodness * 0.7);
	col *= patchy > 0.56 ? 1.13 : patchy < 0.4 ? 0.88 : 1.0;
	float lit = dot(n, normalize(light_dir));
	col *= lit > 0.45 ? vec3(1.16, 1.12, 1.0) : lit > 0.1 ? vec3(1.0) : vec3(0.8, 0.82, 0.92);

	float far = length(wp - CAMERA_POSITION_WORLD);

	if (east > 0.0) {
		float level_ground = smoothstep(0.88, 0.95, n.y) * (1.0 - smoothstep(130.0, 210.0, h));
		vec3 warm = mix(east_grass, east_gold, smoothstep(90.0, 300.0, h) * 0.8);
		warm *= lit > 0.1 ? 1.12 : 0.78;
		col = mix(col, warm, east * (1.0 - woodness * 0.8) * 0.62);
		if (level_ground > 0.0) {
			vec2 f = mat2(vec2(0.92, 0.39), vec2(-0.39, 0.92)) * wp.xz / vec2(58.0, 38.0);
			f.x += 0.5 * step(0.5, fract(f.y * 0.5));
			vec2 plot = floor(f);
			float pick = hash21(plot + 41.0);
			vec3 crop = pick < 0.3 ? east_gold : pick < 0.45 ? east_rose : pick < 0.75 ? east_grass : col;
			vec2 in_plot = fract(f);
			// Rows along each plot, and a dark hedge line round it.
			crop *= 1.0 - 0.14 * stripe(in_plot.y * 9.0 + pick, 0.45) * drawable(f.y * 9.0);
			float edge = max(1.0 - smoothstep(0.02, 0.05, in_plot.x), 1.0 - smoothstep(0.03, 0.08, in_plot.y));
			crop = mix(crop, wood, edge * 0.8 * drawable(f.x * 8.0));
			col = mix(col, crop, east * level_ground * (1.0 - woodness));
		}
	}

	// Gullies down the flank and the ribs between them, pastures and snow:
	// broad shapes of value, so that the mountain has a drawing from afar.
	float flank = smoothstep(75.0, 130.0, h) * smoothstep(0.015, 0.06, 1.0 - n.y);
	float run = shapes.x;
	col = mix(col, col * vec3(0.6, 0.66, 0.78), flank * smoothstep(0.62, 0.66, run));
	col = mix(col, col * vec3(1.3, 1.27, 1.12), flank * (1.0 - smoothstep(0.3, 0.34, run)));
	float grass = shapes.y;
	col = mix(col, pasture, smoothstep(0.63, 0.66, grass) * (1.0 - woodness) * (1.0 - smoothstep(300.0, 400.0, h)) * 0.75);
	float drift_of = shapes.z;
	float snowy = smoothstep(snow_from, snow_from + 80.0, h) * step(0.86, drift_of) * (1.0 - woodness)
		* smoothstep(25.0, 110.0, far);
	col = mix(col, lit > 0.2 ? snow : snow * vec3(0.55, 0.68, 0.78), snowy);

	// The first sun on the crests that face it.
	float crest = smoothstep(sun_down_to, sun_down_to + 210.0, h + 90.0 * (broad.z - 0.5))
		* smoothstep(120.0, 420.0, far);
	col = mix(col, sunlit, crest * smoothstep(0.25, 0.65, lit) * 0.42);
	// Down the far valley the sun has reached lower.
	col = mix(col, sunlit, east * smoothstep(110.0, 260.0, h + 90.0 * (broad.z - 0.5)) * smoothstep(0.2, 0.6, lit) * 0.38);

	// Rock bands across the steep flanks, in broken lengths.
	float bed = (wp.y + 22.0 * rise) / 47.0;
	float crag = smoothstep(0.1, 0.2, 1.0 - n.y) * step(0.46, broad.w);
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
	float stony = smoothstep(scree_from, scree_from + 60.0, h) * smoothstep(0.52, 0.62, stones);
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
