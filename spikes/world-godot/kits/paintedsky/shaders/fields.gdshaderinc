// Flat farmland painted as long parcels lying across the line of travel, with
// ditches that hold the sky. Include after noise and brush.

uniform vec3 crop_0 : source_color;
uniform vec3 crop_1 : source_color;
uniform vec3 crop_2 : source_color;
uniform vec3 crop_3 : source_color;
uniform vec3 crop_4 : source_color;
uniform vec3 crop_5 : source_color;
uniform vec3 fleck : source_color;
uniform vec3 field_edge : source_color;
uniform vec3 ditch : source_color;

vec3 crop_colour(float h) {
	return h < 0.24 ? crop_0 : h < 0.42 ? crop_1 : h < 0.57 ? crop_2 : h < 0.73 ? crop_3 : h < 0.86 ? crop_4 : crop_5;
}

vec3 fields(vec2 xz, float dist) {
	vec2 p = mat2(vec2(0.995, 0.1), vec2(-0.1, 0.995)) * xz;
	// In some quarters the parcels run away from the eye instead of across.
	vec2 quarter = floor(p / vec2(360.0, 460.0));
	vec2 in_quarter = fract(p / vec2(360.0, 460.0)) * vec2(360.0, 460.0);
	float border = min(min(in_quarter.x, 360.0 - in_quarter.x), min(in_quarter.y, 460.0 - in_quarter.y));
	// Width of a pixel on the ground, to keep every boundary soft.
	float soft = min(length(fwidth(xz)), 9.0);
	if (hash21(quarter + 5.0) > 0.58) {
		p = p.yx + vec2(31.0, 57.0);
	}
	// Strips of uneven depth across the view.
	float z = p.y / 31.0 + (vnoise(vec2(p.y / 75.0, 1.5)) - 0.5) * 1.3 + (vnoise(p / 90.0) - 0.5) * 0.06;
	float row = floor(z);
	float x = p.x / mix(90.0, 210.0, hash21(vec2(row, 7.0))) + hash21(vec2(row, 2.0)) * 9.0;
	// Rows a pixel cannot separate are blended, not stepped.
	float zw = max(fwidth(z), 1e-4);
	float other = fract(z) < 0.5 ? row - 1.0 : row + 1.0;
	float share = clamp(0.5 - min(fract(z), 1.0 - fract(z)) / (zw * 1.5), 0.0, 0.5);
	float ox = p.x / mix(90.0, 210.0, hash21(vec2(other, 7.0))) + hash21(vec2(other, 2.0)) * 9.0;
	vec3 beyond = crop_colour(hash21(vec2(floor(ox), other)));
	vec2 id = vec2(floor(x), row);
	float h = hash21(id);
	float h2 = hash21(id + 41.0);
	vec3 c = mix(crop_colour(h) * (0.94 + 0.12 * h2), beyond, share);
	// Big soft patches, then the painter's dabs: pale ones over dark ones.
	c *= 0.93 + 0.14 * smoothstep(0.35, 0.65, vnoise(p * vec2(0.02, 0.07)));
	float under = ground_dabs(p + 31.0, dist * 0.55, vec2(0.75, 0.42), 0.6);
	c = mix(c, under > 0.0 ? mix(c, fleck, 0.4) : c * 0.7, abs(under) * 0.75);
	float over = ground_dabs(p, dist, vec2(0.36, 0.2), 0.42);
	c = mix(c, over > 0.0 ? mix(c, fleck, 0.8) : c * 0.66, abs(over) * (0.65 + 0.25 * h2));
	// Windrows, stubble and flowering strips that carry the middle distance.
	float mid = smoothstep(25.0, 70.0, dist) * (1.0 - smoothstep(260.0, 600.0, dist));
	float streak = vnoise(vec2(p.x * 0.028 + h * 9.0, p.y * 0.42));
	c = mix(c, fleck, smoothstep(0.66, 0.74, streak) * mid * 0.55);
	c *= 1.0 - smoothstep(0.64, 0.74, vnoise(vec2(p.x * 0.05 + 7.0, p.y * 0.3))) * mid * 0.22;
	// Sown rows in some parcels.
	if (h2 > 0.62) {
		float fade = 1.0 - smoothstep(30.0, 140.0, dist);
		c *= 1.0 + smoothstep(-0.4, 0.4, sin(p.y * 3.6)) * 0.13 * fade - 0.06 * fade;
	}
	// The boundary: a rough grass edge on both sides of it, and along some a ditch.
	float depth = fract(z) * 31.0 + (vnoise(p * vec2(0.45, 0.1)) - 0.5) * 1.6;
	float across = min(depth, 31.0 - depth);
	float side = min(fract(x), 1.0 - fract(x)) * 140.0 + (vnoise(p * vec2(0.1, 0.45)) - 0.5) * 1.6;
	float grassy = max(1.0 - smoothstep(0.5 - soft, 1.7 + soft, across), 1.0 - smoothstep(0.5 - soft, 1.6 + soft, side));
	grassy = max(grassy, 1.0 - smoothstep(1.5 - soft, 3.5 + soft, border));
	c = mix(c, field_edge, grassy * mix(1.0, 0.55, smoothstep(1.0, 6.0, soft)));
	if (hash21(vec2(row, 19.0)) > 0.66) {
		float wet = (1.0 - smoothstep(0.6, 1.1 + soft, abs(depth - 1.4))) / max(1.0, fwidth(depth));
		c = mix(c, ditch, wet * 0.85 * (1.0 - smoothstep(60.0, 170.0, dist)));
	}
	return c;
}
