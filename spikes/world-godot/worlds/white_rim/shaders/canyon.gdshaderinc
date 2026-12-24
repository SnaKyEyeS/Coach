// The colours of White Rim Road: rock coloured by its height alone, so that the
// layers agree everywhere, a painted light in stepped tones, and air.
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 light_dir = vec3(0.84, 0.37, 0.39);
uniform vec3 light_tint : source_color = vec3(1.0, 0.97, 0.92);
uniform vec3 shade_tint : source_color = vec3(0.77, 0.66, 0.72);
uniform vec3 deep_tint : source_color = vec3(0.60, 0.48, 0.60);
uniform float high = 1.09;
uniform vec3 haze_colour : source_color = vec3(0.68, 0.66, 0.74);
uniform float haze_near = 250.0;
uniform float haze_far = 7500.0;
uniform float haze_max = 0.78;
uniform float shadow_level = -400.0;  // below this height the sun is gone
uniform vec3 shadow_tint : source_color = vec3(0.78, 0.69, 0.84);
// Down in the gorge, what the lit wall opposite throws onto the faces turned
// from the sun; a factor, white for none.
uniform vec3 bounce = vec3(1.0);

vec3 lin(vec3 c) {
	return pow(c, vec3(2.2));
}

vec3 canyon_light(vec3 col, vec3 n, vec3 wp) {
	float d = dot(n, normalize(light_dir));
	// A low sun still lies on the flats: red ground does not turn to shade.
	d += max(n.y, 0.0) * max(0.36 - normalize(light_dir).y, 0.0);
	// Down in the gorge the far walls throw light back: shade stays readable.
	float back = smoothstep(-50.0, -90.0, wp.y);
	vec3 shade = mix(shade_tint, light_tint, 0.3 * back);
	vec3 gloom = mix(deep_tint, shade_tint, 0.8 * back);
	if (d > 0.62) {
		col *= light_tint * high;
	} else if (d > 0.2) {
		col *= light_tint;
	} else if (d > -0.2) {
		col *= shade;
	} else {
		col *= gloom;
	}
	if (d <= 0.2) {
		col *= mix(vec3(1.0), bounce, smoothstep(-60.0, -130.0, wp.y));
	}
	if (shadow_level > -399.0) {
		float edge = shadow_level + (vnoise(wp.xz / 120.0) - 0.5) * 50.0;
		col *= mix(shadow_tint, vec3(1.0), smoothstep(edge - 2.0, edge + 2.0, wp.y));
	}
	return col;
}

vec3 canyon_air(vec3 col, vec3 wp, vec3 eye) {
	float d = distance(wp, eye);
	float a = clamp((d - haze_near) / (haze_far - haze_near), 0.0, 1.0);
	col = mix(col, haze_colour, pow(a, 0.7) * haze_max);
	// The gorge lies under a layer of its own: what is below the White Rim is
	// a clear step paler and bluer than the rim one looks over.
	float deep = smoothstep(-60.0, -110.0, wp.y) * smoothstep(60.0, 350.0, d);
	return mix(col, haze_colour, 0.07 * deep);
}

// A dark line about `w` of a period wide, fading out when it is too thin to draw.
float line_at(float t, float w) {
	float f = fwidth(t) + 0.0001;
	float a = 1.0 - smoothstep(w, w + f, abs(fract(t) - 0.5));
	return a * clamp(1.6 - f * 5.0, 0.0, 1.0);
}

// Value noise that is flat within triangles: its contours are straight lines,
// so that patches of it have the corners of broken rock. 0 to 1.
float facet(vec2 p) {
	vec2 q = p + (p.x + p.y) * 0.366;
	vec2 i = floor(q);
	vec2 f = fract(q);
	vec2 o = f.x > f.y ? vec2(1.0, 0.0) : vec2(0.0, 1.0);
	vec2 a = f.x > f.y ? vec2(f.x - f.y, f.y) : vec2(f.y - f.x, f.x);
	return hash21(i) * (1.0 - a.x - a.y) + hash21(i + o) * a.x + hash21(i + 1.0) * a.y;
}

// A floor broken into plates: `tone` -0.5 to 0.5 is the plate's own, and the
// result is how much of a crack this point lies in.
float plates(vec2 p, float size, out float tone) {
	vec2 q = p / size * vec2(0.8, 1.25) + vec2(facet(p / (size * 0.9)), facet(p / (size * 0.9) + 9.0)) * 1.7
			+ vec2(facet(p / (size * 0.3)), facet(p / (size * 0.3) + 4.0)) * 0.3;
	vec2 i = floor(q);
	float best = 9.0;
	float next = 9.0;
	for (int y = -1; y <= 1; y++) {
		for (int x = -1; x <= 1; x++) {
			vec2 c = i + vec2(float(x), float(y));
			vec2 at = c + vec2(hash21(c), hash21(c + 17.0));
			float d = distance(q, at);
			if (d < best) {
				next = best;
				best = d;
				tone = hash21(c + 5.0) - 0.5;
			} else if (d < next) {
				next = d;
			}
		}
	}
	float w = fwidth(q.x) + fwidth(q.y);
	// Not every joint is open.
	return (1.0 - smoothstep(0.025, 0.025 + w, next - best)) * clamp(1.4 - w * 2.5, 0.0, 1.0)
		* smoothstep(0.34, 0.52, facet(p / (size * 1.3) + 3.0));
}

// Jointed rock: the face is cut into blocks of its beds, each a little
// lighter or darker than the next, with a thin crack between. `h` is the beds'
// height, `w` the blocks' width.
float blocks(float q, float y, float h, float w, out float crack) {
	float row = floor(y / h);
	float t = q / w * (0.7 + 0.6 * hash21(vec2(row, 5.0))) + hash21(vec2(row, 1.0)) * 7.0;
	float fy = fwidth(y / h) + 0.001;
	float ft = fwidth(t) + 0.001;
	float bed = 1.0 - smoothstep(0.05, 0.05 + fy, abs(fract(y / h) - 0.5));
	float joint = 1.0 - smoothstep(0.025, 0.025 + ft, abs(fract(t) - 0.5));
	joint *= step(0.6, hash21(vec2(floor(t + 0.5), row)));
	bed *= smoothstep(0.34, 0.5, vnoise(vec2(q / (w * 1.7), row * 3.7)));
	crack = max(bed * clamp(1.5 - fy * 4.0, 0.0, 1.0), joint * clamp(1.5 - ft * 4.0, 0.0, 1.0));
	// Shifted half a bed, so that a block lies between two bed lines.
	float pick = hash21(vec2(floor(t + 0.5), floor(y / h + 0.5)));
	return (pick - 0.5) * clamp(1.6 - max(fy, ft) * 2.5, 0.0, 1.0);
}

// The layers, top down, at height y. `steep` is 1 on a face, 0 on a flat;
// `rim` marks the rock that is the White Rim itself.
// `joints` false: the colours of the beds alone, for what is too far to show
// more.
vec3 strata(vec3 wp, float steep, float near, bool rim, bool joints) {
	float warp = (vnoise(wp.xz / 90.0) - 0.5) * 3.0 + (vnoise(wp.xz / 13.0) - 0.5) * 0.7;
	float y = wp.y + warp;
	// Along the face, whichever way it runs.
	float q = wp.x + wp.z * 0.55;
	float big = vnoise(vec2(q / 23.0, y / 46.0));
	vec3 col;
	float crack = 0.0;
	// The size of the beds and blocks near the eye, and how strongly they show.
	float bed_h = 3.0;
	float bed_w = 5.0;
	float tone = 0.12;
	float line = 0.22;
	if (y > 315.0) {
		// The top sandstone: thin beds of buff, tan, rose and grey-brown,
		// weathered in patches, dark varnish hanging from the top.
		float pick = hash21(vec2(floor((y + vnoise(vec2(q / 45.0, 8.0)) * 3.0) / 2.9), 13.0));
		col = pick < 0.34 ? vec3(0.82, 0.64, 0.46) : pick < 0.6 ? vec3(0.73, 0.53, 0.38)
				: pick < 0.8 ? vec3(0.74, 0.47, 0.35) : pick < 0.9 ? vec3(0.60, 0.46, 0.38) : vec3(0.87, 0.72, 0.53);
		col *= 1.0 - 0.13 * step(0.62, facet(vec2(q / 9.0, y / 5.0)));
		float run = step(0.63, vnoise(vec2(q / 3.6, y / 45.0))) * step(0.45, vnoise(vec2(q / 17.0, 2.0)));
		col = mix(col, vec3(0.50, 0.31, 0.26), run * smoothstep(322.0, 336.0, y + vnoise(vec2(q / 2.0, 1.0)) * 12.0) * steep);
		bed_h = 2.9; bed_w = 8.0; tone = 0.14; line = 0.36;
	} else if (y > 290.0) {
		col = mix(vec3(0.63, 0.29, 0.21), vec3(0.72, 0.37, 0.24), step(0.5, vnoise(vec2(q / 30.0, y / 3.5))));
		bed_h = 4.2; bed_w = 7.0; tone = 0.18; line = 0.3;
	} else if (y > 188.0) {
		// The red wall: flat panels, dark varnish hanging from the top.
		col = mix(vec3(0.76, 0.33, 0.21), vec3(0.82, 0.41, 0.25), step(0.55, big));
		float hang = vnoise(vec2(q / 6.5, y / 130.0));
		float len = vnoise(vec2(q / 11.0, 3.0));
		col = mix(col, vec3(0.52, 0.21, 0.19), step(0.63, hang) * smoothstep(0.0, 0.1, y - 188.0 - len * 80.0));
		float fine = vnoise(vec2(q / 1.7, y / 40.0));
		col = mix(col, vec3(0.56, 0.23, 0.19), step(0.72, fine) * step(0.5, vnoise(vec2(q / 9.0, y / 25.0))) * steep * 0.8);
		bed_h = 6.5; bed_w = 4.5; tone = 0.13; line = 0.2 + 0.1 * near;
	} else if (y > 162.0) {
		col = mix(vec3(0.62, 0.55, 0.45), vec3(0.70, 0.60, 0.47), step(0.5, vnoise(vec2(q / 50.0, y / 5.0))));
		bed_h = 2.2; bed_w = 6.0; tone = 0.2; line = 0.3;
	} else if (y > 68.0) {
		float t = floor(y / 9.0 + vnoise(vec2(q / 200.0, 2.0)) * 0.8);
		float pick = hash21(vec2(t, 7.0));
		col = pick < 0.28 ? vec3(0.60, 0.31, 0.32) : pick < 0.66 ? vec3(0.72, 0.36, 0.24) : pick < 0.9 ? vec3(0.62, 0.29, 0.22) : vec3(0.70, 0.52, 0.42);
		col *= 1.0 - 0.14 * step(0.68, vnoise(vec2(q / 8.0, y / 60.0)));
		bed_h = 2.3; bed_w = 3.5; tone = 0.14; line = 0.2;
	} else if (y > 11.0 || (!rim && y > -12.5)) {
		col = mix(vec3(0.53, 0.23, 0.19), vec3(0.66, 0.31, 0.21), step(0.52, vnoise(vec2(q / 45.0, y / 3.0))));
		bed_h = 3.1; bed_w = 4.0; tone = 0.18; line = 0.33;
	} else if (y > -12.5) {
		// The White Rim: cream on top, its face banded and darker downwards.
		col = mix(vec3(0.90, 0.77, 0.60), vec3(0.83, 0.66, 0.49), step(0.55, facet(vec2(q / 9.0, y / 2.2))));
		float low = y + (facet(vec2(q / 6.0, 3.0)) - 0.5) * 2.0;
		col = mix(col, vec3(0.75, 0.55, 0.40), steep * step(low, -3.4));
		col = mix(col, vec3(0.62, 0.40, 0.31), steep * step(low, -7.6));
		col = mix(col, vec3(0.62, 0.40, 0.31), steep * step(0.74, facet(vec2(q / 2.6, y / 14.0))) * 0.8);
		bed_h = 4.3; bed_w = 11.0; tone = 0.08; line = 0.3 * steep;
	} else if (y > -62.0) {
		col = mix(vec3(0.62, 0.27, 0.19), vec3(0.72, 0.34, 0.22), step(0.5, facet(vec2(q / 6.0, y / 26.0))));
		col = mix(col, vec3(0.46, 0.19, 0.18), steep * step(0.66, facet(vec2(q / 2.4, y / 34.0))));
		// In the shadow of the overhang.
		col *= mix(1.0, 0.55, steep * smoothstep(-21.0, -13.0, y + (facet(vec2(q / 4.0, 1.0)) - 0.5) * 6.0));
		bed_h = 7.0; bed_w = 3.2; tone = 0.14; line = 0.24;
	} else {
		// The inner canyon: each terrace a lit tread over a dark riser, a
		// little cooler and darker the deeper it lies.
		float deep = clamp((-62.0 - y) / 220.0, 0.0, 1.0);
		vec3 tread = mix(vec3(0.82, 0.52, 0.36), vec3(0.62, 0.38, 0.33), deep);
		tread = mix(tread, tread * vec3(0.90, 0.86, 0.90), step(0.62, vnoise(wp.xz / 60.0 + 9.0)));
		// One pale bed runs round the whole gorge.
		// On the faces only: a flat at this height would be a sheet of it.
		float pale = step(-164.0, y) * step(y, -143.0) * step(0.5, steep);
		tread = mix(tread, vec3(0.90, 0.74, 0.55), pale);
		// Seen from above the faces are hidden, so the treads tell the steps:
		// darker and cooler the deeper, unequal ranks, a pale lip on two.
		tread *= y < -245.0 ? 0.80 : y < -215.0 ? 1.06 : y < -192.0 ? 0.90 : y < -165.0 ? 1.04 : 0.86;
		tread = mix(tread, vec3(0.90, 0.72, 0.56), step(-250.0, y) * step(y, -248.5));
		tread = mix(tread, vec3(0.90, 0.72, 0.56), step(-188.5, y) * step(y, -187.0));
		tread = mix(tread, tread * vec3(0.84, 0.76, 0.82), step(0.64, facet(wp.xz / 130.0 + 21.0)));
		// The cap of the long table in the loop.
		tread = mix(tread, vec3(0.87, 0.68, 0.52), step(-149.0, y) * step(y, -143.0));
		vec3 riser = mix(vec3(0.55, 0.23, 0.20), vec3(0.36, 0.16, 0.21), deep);
		riser = mix(riser, riser * 1.22, step(0.5, vnoise(vec2(q / 50.0, y / 7.0))));
		col = mix(tread, riser, step(0.5, steep));
		bed_h = 9.0; bed_w = 14.0; tone = 0.08; line = 0.22 * steep;
	}
	if (!joints) {
		return col;
	}
	// Beds wander a little, or they would read as ruled lines.
	// At hand the beds lie straighter: a wandering line there is a scratch.
	float wander = 1.0 - 0.75 * near * steep;
	float yb = y + ((vnoise(vec2(q / 17.0, y / 9.0)) - 0.5) * 2.6 + (vnoise(vec2(q / 4.0, y / 3.0)) - 0.5) * 0.7) * wander;
	float shade = blocks(q + (vnoise(vec2(q / 5.0, y / 4.0)) - 0.5) * 3.0 * wander, yb, bed_h, bed_w, crack);
	col *= 1.0 + shade * tone * 1.6 * mix(0.4, 1.0, steep);
	col *= 1.0 - crack * line * mix(0.25, 1.0, steep);
	// Close to the eye: a second scale of broken stone.
	if (near > 0.0) {
		float fine;
		float s2 = blocks(q * 1.0 + wp.z * 0.45, yb + q * 0.07, bed_h / 3.0, bed_w / 3.0, fine);
		col *= 1.0 + s2 * 0.16 * near * steep;
		col *= 1.0 - fine * 0.2 * near * steep * step(0.55, vnoise(vec2(q / 3.0, y / 2.0)));
		col *= 1.0 + 0.09 * near * (step(0.72, vnoise(vec2(q / 1.6, y / 1.1))) - step(0.75, vnoise(vec2(q / 2.3 + 5.0, y / 1.4))));
	}
	return col;
}
