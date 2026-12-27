shader_type spatial;
render_mode unshaded, cull_disabled;
// Alpine grass laid in dabs, with flowers as specks of colour further out,
// scree and lake shores. Vertex colour: r scree, g shore.

#include "../../core/shaders/noise.gdshaderinc"
#include "../../kits/paintedsky/shaders/weather.gdshaderinc"
#include "../../kits/paintedsky/shaders/brush.gdshaderinc"

uniform vec3 grass_dark : source_color;
uniform vec3 grass : source_color;
uniform vec3 grass_light : source_color;
uniform vec3 straw : source_color;
uniform vec3 stone : source_color;
uniform vec3 stone_light : source_color;
uniform vec3 pink : source_color;
uniform vec3 to_sun;

varying vec3 world;
varying vec3 normal;
// The broad patches, metres to hundreds of metres across, are read once at
// each corner of the ground's mesh: broad, straw, rose drift, gentian.
varying vec4 patches;
varying float shrubs;

void vertex() {
	world = VERTEX + MODEL_MATRIX[3].xyz;
	normal = NORMAL;
	vec2 p = world.xz;
	patches = vec4(vnoise(p * 0.018), vnoise(p * 0.007 + 9.0), vnoise(p * 0.045 + 3.0), vnoise(p * 0.033 + 51.0));
	shrubs = vnoise(p * 0.021 + 17.0);
}

void fragment() {
	float dist = length(world - CAMERA_POSITION_WORLD);
	vec2 p = world.xz;
	vec3 c = mix(grass_dark, grass, smoothstep(0.25, 0.6, patches.x * 0.6 + vnoise(p * 0.09) * 0.4));
	c = mix(c, straw, smoothstep(0.55, 0.75, patches.y) * 0.7);
	float under = ground_dabs(p + 31.0, dist * 0.55, vec2(0.8, 0.42), 0.6);
	c = mix(c, under > 0.0 ? mix(c, grass_light, 0.6) : grass_dark, abs(under) * 0.7);
	float over = ground_dabs(p, dist, vec2(0.34, 0.17), 0.45);
	c = mix(c, over > 0.0 ? grass_light : grass_dark * 0.8, abs(over) * 0.7);
	// Each of what follows is worked out only where it can show: the ground
	// fills half the picture, and this was most of the frame.
	float up = normalize(normal).y;
	// Drifts of alpine rose, far enough off to be dabs of colour.
	float drift = dist < 12.0 ? 0.0 : smoothstep(0.66, 0.74, patches.z);
	if (drift > 0.0) {
		c = mix(c, pink, max(ground_dabs(p + 77.0, dist * 0.7, vec2(0.3, 0.2), 0.55), 0.0) * drift * 0.9);
	}
	// Patches of dwarf shrub (dark) and yellow gentian; cattle tracks that
	// keep their level along the slopes; snow lying late up high.
	float shrub = dist < 9.0 || shrubs < 0.55 ? 0.0 : smoothstep(0.64, 0.7, shrubs * 0.8 + vnoise(p * 0.12) * 0.2);
	if (shrub > 0.0) {
		float knot = ground_dabs(p + 13.0, dist * 0.6, vec2(0.7, 0.5), 0.8);
		c = mix(c, vec3(0.045, 0.085, 0.03) * (1.0 + knot * 0.5), shrub * (0.55 + 0.4 * abs(knot)));
	}
	float gold = dist < 10.0 ? 0.0 : smoothstep(0.69, 0.75, patches.w);
	if (gold > 0.0) {
		c = mix(c, vec3(0.75, 0.5, 0.05), max(ground_dabs(p + 5.0, dist * 0.7, vec2(0.34, 0.22), 0.5), 0.0) * gold);
	}
	float slope = 1.0 - up;
	if (dist >= 14.0 && slope > 0.008) {
		float level = world.y / 7.0 + vnoise(p * 0.012) * 2.0;
		float track = abs(fract(level) - 0.5);
		track = (1.0 - smoothstep(0.035, 0.035 + fwidth(world.y) / 7.0 * 1.5, track)) * smoothstep(0.008, 0.03, slope)
				* step(0.45, vnoise(p * 0.03 + 8.0));
		c = mix(c, straw * 1.25, track * 0.7);
	}
	float high = dist < 30.0 ? 0.0 : smoothstep(150.0, 215.0, world.y);
	if (high > 0.0) {
		float lie = vnoise(p * vec2(0.035, 0.08) + 29.0) * 0.7 + vnoise(p * 0.2) * 0.3;
		if (lie > 0.67) {
			lie += ground_dabs(p + 3.0, dist * 0.6, vec2(1.6, 0.5), 0.7) * 0.08;
			float snow = smoothstep(0.75, 0.82, lie) * high;
			c = mix(c, vec3(0.55, 0.64, 0.7) * (0.92 + vnoise(p * 0.4) * 0.2), snow * 0.9);
		}
	}
	// Scree: broken stone in two tones; also on the steep.
	float rock = clamp(max(COLOR.r, smoothstep(0.82, 0.66, up)), 0.0, 1.0);
	if (rock > 0.0) {
		rock = smoothstep(0.25, 0.6, rock + (vnoise(p * 0.4) - 0.5) * 0.5);
	}
	if (rock > 0.0) {
		// Height shears the pattern, so that a steep face is not streaked.
		p += vec2(world.y * 0.6, world.y * 1.5);
		float s1 = ground_dabs(p * vec2(1.0, 1.6) + 5.0, dist * 0.8, vec2(0.55, 0.45), 0.85);
		float s2 = ground_dabs(p + 41.0, dist * 0.5, vec2(1.7, 1.3), 0.7);
		vec3 sc = mix(stone, s2 > 0.0 ? stone_light : stone * 0.72, abs(s2) * 0.8);
		sc = mix(sc, s1 > 0.0 ? stone_light * 1.08 : stone * 0.62, abs(s1) * 0.85);
		c = mix(c, sc, rock);
	}
	// Pale washed gravel beside the torrents.
	if (COLOR.b > 0.14) {
		float wash = smoothstep(0.35, 0.75, COLOR.b + (vnoise(p * 1.3) - 0.5) * 0.4);
		c = mix(c, mix(stone_light * 1.1, stone, step(0.55, vnoise(p * 2.6))), wash);
	}
	// A pale wet rim of gravel round the tarns.
	if (COLOR.g > 0.55) {
		c = mix(c, mix(stone_light, stone, vnoise(p * 1.7)), smoothstep(0.55, 0.9, COLOR.g));
	}
	float lit = smoothstep(0.2, 0.75, dot(normalize(normal), to_sun));
	c *= mix(vec3(0.8, 0.85, 0.95), vec3(1.05, 1.03, 0.97), lit);
	ALBEDO = weathered(c, cloud_shadow(p, TIME));
}
