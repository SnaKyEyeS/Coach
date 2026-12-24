shader_type spatial;
render_mode unshaded;
// Dyke road. UV = (m across, m along). surface: 0 old concrete, 1 gravel with
// ruts and a grass crown, 2 cobbles.

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"
#include "brush.gdshaderinc"

uniform int surface = 1;
uniform vec3 base : source_color;
uniform vec3 worn : source_color;
uniform vec3 dark : source_color;
uniform vec3 pale : source_color;
uniform vec3 grass : source_color;
uniform vec3 grass_light : source_color;

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec2 p = UV;
	float wob = (vnoise(p * vec2(1.7, 0.5)) - 0.5) * 0.28;
	float ax = abs(p.x + wob);
	float rut = 1.0 - smoothstep(0.16, 0.36, abs(ax - 0.62));
	vec3 c = mix(base, worn, smoothstep(0.35, 0.65, vnoise(p * vec2(0.9, 0.22))));
	float s = dabs(p.yx / vec2(0.34, 0.12), 0.55);
	float s2 = dabs(p.yx / vec2(1.2, 0.3) + 9.0, 0.4);
	if (surface == 2) {
		// Flemish setts: rows across the road, rounded and uneven.
		vec2 q = p / vec2(0.2, 0.13);
		// Each row has its own size of stone and its own wander.
		float course = floor(q.y);
		q.x *= 0.75 + 0.55 * hash21(vec2(course, 3.0));
		q.x += course * 0.47 + (vnoise(vec2(q.y * 3.0, 0.0)) - 0.5) * 0.4 + vnoise(vec2(p.x * 2.3, course * 5.0)) * 0.8;
		vec2 id = floor(q);
		vec2 f = fract(q) - 0.5;
		f += (vec2(vnoise(q * 3.0), vnoise(q * 3.0 + 7.0)) - 0.5) * 0.22;
		float h = hash21(id);
		f *= 0.88 + 0.34 * hash21(id + 9.0);
		float fade = 1.0 - smoothstep(0.3, 0.8, max(fwidth(q.x), fwidth(q.y)));
		float stone = 1.0 - smoothstep(0.34, 0.5, max(abs(f.x), abs(f.y)) * 0.6 + length(f) * 0.45);
		vec3 sett = mix(base, h > 0.55 ? pale : worn, h) * (0.9 + 0.25 * h);
		sett = mix(sett, pale, smoothstep(0.1, 0.4, f.y + f.x * 0.3) * 0.35);
		c = mix(mix(base, pale, 0.2), mix(dark, sett, stone), fade);
		c = mix(c, c * 1.12, rut);
	} else if (surface == 1) {
		// Two packed pale tracks, long strokes along the way, pebbles in drifts.
		c = mix(c, pale, rut * (0.6 + 0.4 * vnoise(p * vec2(3.0, 0.3))));
		float eye = length(world - CAMERA_POSITION_WORLD);
		float grain = ground_dabs(p, eye, vec2(0.2, 0.13), 0.55);
		c = mix(c, grain > 0.0 ? pale : dark, abs(grain) * 0.6 * (1.0 - rut * 0.45));
	} else {
		// Old Flemish concrete: quiet, slab joints ticking by, a few patches.
		c = mix(base, worn, smoothstep(0.4, 0.6, vnoise(p * vec2(0.5, 0.08))) * 0.6);
		c = mix(c, pale, rut * 0.3);
		float joint = abs(fract(p.y / 5.0) - 0.5) * 5.0;
		c = mix(c, dark, (1.0 - smoothstep(0.02, 0.04 + fwidth(p.y), 2.5 - joint)) * 0.6);
		c = mix(c, dark, (1.0 - smoothstep(0.012, 0.02 + fwidth(p.x), abs(p.x + wob * 0.15))) * 0.45);
		vec2 cell = floor(vec2(p.x / 1.1 + 0.5, p.y / 2.3));
		float patch = step(0.93, hash21(cell));
		c = mix(c, dark * 1.25, patch * 0.45);
	}
	float crown = surface == 1 ? 1.0 - smoothstep(0.1, 0.2, ax + (vnoise(p * vec2(14.0, 5.0)) - 0.5) * 0.22) : 0.0;
	crown *= step(0.42, vnoise(p * vec2(0.3, 0.12) + 3.0) + 0.12);
	// Grass tongues reaching in from the verge, sharp as brush marks.
	float reach = (surface == 1 ? 1.34 : 1.52) - 0.22 * vnoise(vec2(p.y * 2.3, step(0.0, p.x) * 9.0)) * vnoise(vec2(p.y * 0.5, 1.0))
			- 0.14 * pow(vnoise(vec2(p.y * 9.0 + p.x * 5.0, p.x)), 3.0);
	float edge = smoothstep(reach - fwidth(p.x), reach + fwidth(p.x), abs(p.x));
	float g = max(crown * 0.9, edge);
	c = mix(c, mix(grass, grass_light, step(0.6, vnoise(p * vec2(8.0, 2.5)))), g);
	ALBEDO = weathered(c, cloud_shadow(world.xz, TIME));
}
