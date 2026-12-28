// Coins of sunlight through leaves: scattered soft ovals, gathered in patches.

float coins(vec2 p, float time) {
	p += vec2(sin(time * 0.8 + p.y * 0.4), cos(time * 0.6 + p.x * 0.5)) * 0.05;
	float patchy = tnoise(p * 0.22 + 4.0);
	float light = 0.0;
	for (int layer = 0; layer < 2; layer++) {
		float cell = layer == 0 ? 0.62 : 0.29;
		vec2 q = p / cell + float(layer) * 7.3;
		vec2 c = floor(q) + step(0.5, fract(q)) - 1.0;
		for (int j = 0; j <= 1; j++) {
			for (int i = 0; i <= 1; i++) {
				vec2 n = c + vec2(float(i), float(j));
				float h = hash21(n);
				if (h > patchy * 1.25 - 0.12) continue;
				vec2 at = n + 0.5 + (vec2(hash21(n + 3.1), hash21(n + 5.7)) - 0.5) * 0.5;
				float r = 0.2 + 0.36 * hash21(n + 9.2);
				// No two holes in the leaves alike: each lies its own way, some
				// round, some long, and half carry a second, smaller lobe.
				float k = fract(h * 37.31);
				float turn = fract(h * 91.73) * 6.283;
				vec2 along = vec2(cos(turn), sin(turn));
				vec2 rel = q - at;
				vec2 d = vec2(dot(rel, along), dot(rel, vec2(-along.y, along.x))) * vec2(1.0, 1.15 + 1.3 * k);
				float dist = length(d);
				if (fract(h * 53.17) > 0.5) {
					dist = min(dist, length(d - vec2(r * 0.95, r * (k - 0.5))) + r * 0.3);
				}
				light = max(light, 1.0 - smoothstep(r * 0.72, r, dist));
			}
		}
	}
	return light;
}
