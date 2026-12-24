shader_type canvas_item;
render_mode blend_disabled;
// Paints cumulus into an azimuth/elevation panorama, once. Each cloud is a heap
// of round dabs lit from the upper left, flat and grey underneath, over a slab
// of its own shadow. Clouds are painted in list order, far ones first.

uniform vec4 clouds[64]; // azimuth, base elevation, half width, height (radians)
uniform int count = 0;
uniform vec2 span; // lowest and highest elevation of the panorama (radians)
uniform vec3 lit : source_color;
uniform vec3 half_lit : source_color;
uniform vec3 shaded : source_color;
uniform vec3 belly : source_color;
uniform float solid = 1.0;

float hash21(vec2 p) {
	vec3 q = fract(vec3(p.xyx) * 0.1031);
	q += dot(q, q.yzx + 33.33);
	return fract((q.x + q.y) * q.z);
}

float vnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	return mix(mix(hash21(i), hash21(i + vec2(1, 0)), f.x), mix(hash21(i + vec2(0, 1)), hash21(i + vec2(1, 1)), f.x), f.y);
}

float fbm(vec2 p) {
	return vnoise(p) * 0.55 + vnoise(p * 2.1 + 7.0) * 0.3 + vnoise(p * 4.7 + 3.0) * 0.15;
}

void fragment() {
	float az = UV.x * TAU - PI;
	float el = mix(span.y, span.x, UV.y);
	vec4 acc = vec4(0.0);
	for (int k = 0; k < count; k++) {
		vec4 cl = clouds[k];
		float dx = mod(az - cl.x + PI, TAU) - PI;
		vec2 q = vec2(dx, el - cl.y) / cl.w;
		float wide = cl.z / cl.w;
		if (abs(q.x) > wide + 0.8 || q.y < -0.75 || q.y > 1.55) {
			continue;
		}
		vec2 seed = vec2(float(k) * 13.7, float(k) * 4.1);
		// Ragged, brushed outlines: a slow warp and a fine one.
		vec2 w = q;
		w += (vec2(fbm(q * 2.3 + seed), fbm(q * 2.3 + seed + 31.0)) - 0.5) * 0.26;
		w += (vec2(vnoise(q * vec2(9.0, 13.0) + seed), vnoise(q * vec2(9.0, 13.0) + seed + 5.0)) - 0.5) * 0.1;
		// Dry-brush streaks.
		float stroke = fbm(vec2(q.x * 7.0 + q.y * 4.0, q.y * 14.0 - q.x * 2.0) + seed) - 0.5;
		vec3 col = half_lit;
		float a = 0.0;
		const int PUFFS = 26;
		for (int i = 0; i < PUFFS; i++) {
			float t = float(i) / float(PUFFS - 1);
			float h1 = hash21(seed + float(i) * 1.7);
			float h2 = hash21(seed + float(i) * 3.1 + 2.0);
			float h3 = hash21(seed + float(i) * 5.3 + 4.0);
			// Spread evenly from side to side, high puffs first.
			float px = (fract(float(i) * 0.618 + h1 * 0.18 + float(k) * 0.37) * 2.0 - 1.0) * wide * 0.92;
			float env = max(1.0 - pow(abs(px) / wide, 2.0), 0.0);
			env *= 0.7 + 0.6 * vnoise(vec2(px * 1.3 + seed.x, 2.0));
			float r = (0.17 + 0.24 * h2) * (0.55 + 0.65 * env);
			float py = r * 0.45 + (1.0 - t) * max(env * 1.05 - r, 0.0) * (0.55 + 0.45 * h3);
			vec2 rel = (w - vec2(px, py)) / vec2(r * 1.12, r);
			float d = length(rel);
			float cover = 1.0 - smoothstep(0.82, 1.1, d + stroke * 0.3);
			if (cover <= 0.0) {
				continue;
			}
			float light = dot(rel, vec2(-0.45, 0.89)) + stroke * 0.7;
			vec3 pc = mix(half_lit, lit, smoothstep(-0.25, 0.5, light));
			// Lower puffs shade towards the grey.
			pc = mix(pc, shaded, smoothstep(0.55, 0.0, py) * smoothstep(0.3, -0.7, light));
			col = mix(col, pc, cover * (a < 0.02 ? 1.0 : 0.85));
			a = a + cover * (1.0 - a);
		}
		// Flat underside, grey, and the side away from the sun a little dull.
		float base = smoothstep(-0.02, 0.14, w.y + stroke * 0.1);
		a *= base;
		col = mix(col, shaded, smoothstep(0.42, 0.02, w.y + stroke * 0.25) * 0.9);
		col = mix(col, shaded, smoothstep(0.1, 1.1, q.x / wide - q.y * 0.5) * 0.35);
		col *= 1.0 + stroke * 0.07;
		// The slab of shadow it sits on.
		vec2 sr = (w - vec2(0.12 * wide, -0.04)) / vec2(wide * 1.08, 0.2);
		float slab = (1.0 - smoothstep(0.45, 1.25, length(sr) + stroke * 1.1 + (fbm(q * vec2(1.6, 6.0) + seed) - 0.5) * 0.9)) * 0.9;
		vec3 sc = belly * (1.0 + stroke * 0.12);
		float ca = a + slab * (1.0 - a);
		vec3 cc = ca > 0.0 ? (col * a + sc * slab * (1.0 - a)) / ca : sc;
		ca *= solid;
		float oa = ca + acc.a * (1.0 - ca);
		if (oa > 0.0) {
			acc.rgb = (cc * ca + acc.rgb * acc.a * (1.0 - ca)) / oa;
		}
		acc.a = oa;
	}
	// Bleed the colour into the transparent surroundings, for clean filtering.
	COLOR = vec4(acc.a > 0.0 ? acc.rgb : half_lit, acc.a);
}
