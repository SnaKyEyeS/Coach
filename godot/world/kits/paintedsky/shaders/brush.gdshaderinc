// Brush strokes: short soft dabs on a jittered lattice. Include after
// core/shaders/noise.gdshaderinc.

// q is in dab cells (x along the stroke). Returns [-1, 1]: lighter or darker
// dab, 0 between dabs. `amount` is the share of cells that carry one.
float dabs(vec2 q, float amount) {
	// Fade out before a dab is smaller than a few pixels: no shimmer.
	float fade = 1.0 - smoothstep(0.22, 0.6, max(fwidth(q.x), fwidth(q.y)));
	if (fade <= 0.0) {
		return 0.0;
	}
	q.y += (vnoise(q * 0.7) - 0.5) * 0.6;
	q.x += hash21(vec2(floor(q.y), 3.0)) * 7.0;
	vec2 id = floor(q);
	float h = hash21(id);
	float h2 = hash21(id + 17.0);
	vec2 f = fract(q) - 0.5 - (vec2(h2, hash21(id + 5.0)) - 0.5) * 0.25;
	f.y += f.x * (h - 0.5) * 0.5;
	float d = length(f * vec2(2.1, 3.3)) + (vnoise(q * 6.0) - 0.5) * 0.45;
	float body = (1.0 - smoothstep(0.72, 1.0, d)) * step(h, amount);
	return body * (h2 > 0.42 ? 1.0 : -1.0) * fade;
}

// Dabs on the ground that stay about the same size in the picture at any
// distance, as a painter lays them: two neighbouring scales cross-fade. `p` is
// in metres with x the long way of a stroke, `size` the dab cell near the eye.
float ground_dabs(vec2 p, float dist, vec2 size, float amount) {
	float level = clamp(log2(max(dist, 9.0) / 9.0), 0.0, 6.0);
	float l = floor(level);
	float t = smoothstep(0.55, 1.0, fract(level));
	vec2 a = size * vec2(pow(2.0, l), pow(2.6, l));
	vec2 b = size * vec2(pow(2.0, l + 1.0), pow(2.6, l + 1.0));
	a.y = min(a.y, 9.0);
	b.y = min(b.y, 9.0);
	float v = t < 1.0 ? dabs(p / a + l * 17.3, amount) * (1.0 - t) : 0.0;
	return t > 0.0 ? v + dabs(p / b + (l + 1.0) * 17.3, amount) * t : v;
}
