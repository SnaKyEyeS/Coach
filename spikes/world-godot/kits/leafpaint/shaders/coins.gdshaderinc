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
				vec2 d = (q - at) * vec2(1.0, 1.5);
				float r = 0.2 + 0.36 * hash21(n + 9.2);
				light = max(light, 1.0 - smoothstep(r * 0.72, r, length(d)));
			}
		}
	}
	return light;
}
