shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The land. COLOR.r: 1 ground that carries dirt and slickrock where it is flat,
// 0.5 the White Rim's own rock. COLOR.g: beside the road. COLOR.b: over 0.5 the
// cut face above a shelf road (1 at its foot), about 0.3 the fill below one.
#include "canyon.gdshaderinc"

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

// Events painted on the climb's wall (climb.gd): the road there and its grade.
uniform vec4 painted_at[12];
uniform int painted_kind[12];
uniform vec2 painted_heading[12];
uniform int painted_count = 0;

vec3 painted(vec3 col) {
	for (int i = 0; i < painted_count; i++) {
		vec4 at = painted_at[i];
		// u along the road, y above it, `off` to either side of it.
		vec2 to = wp.xz - at.xz;
		vec2 along = painted_heading[i];
		float u = dot(to, along);
		float y = wp.y - at.y - at.w * u;
		float off = abs(to.x * along.y - to.y * along.x);
		if (abs(u) > 110.0 || y < 0.5 || y > 40.0 || off < 2.5 || off > 45.0) {
			continue;
		}
		float grain = facet(vec2(wp.x / 2.6, wp.y / 1.8));
		// Ragged edges, in facets as the rock is.
		float ru = u + (facet(vec2(wp.x / 4.0, wp.y / 3.0) + 7.0) - 0.5) * 4.0;
		float ry = y + (facet(vec2(wp.x / 3.0, wp.y / 2.0) + 3.0) - 0.5) * 2.4;
		float lit = dot(col, vec3(0.45, 0.45, 0.1)) * 0.5 + 0.55;
		// The rock's own runs and cracks show through a change of colour.
		float grained = clamp(dot(col, vec3(0.45, 0.45, 0.1)) * 1.9, 0.6, 1.25);
		int kind = painted_kind[i];
		if (kind == 1) {
			// Desert varnish: blue-black curtains hung from a high ledge.
			float stripe = facet(vec2((u + facet(vec2(wp.y / 7.0, 2.0)) * 1.5) / 2.2, 11.0));
			float foot = 2.0 + 14.0 * facet(vec2(u / 5.0, 5.0));
			if (abs(ru) < 55.0 && ry < 28.0 && ry > foot && stripe > 0.34) {
				// Black curtains, and the tan water marks between them.
				col = stripe > 0.78 ? vec3(0.86, 0.58, 0.38) * (0.8 + 0.3 * grain)
						: mix(col, vec3(0.10, 0.07, 0.12) * (0.8 + 0.5 * grain), stripe > 0.52 ? 0.95 : 0.65);
			}
		} else if (kind == 2) {
			// An alcove: deep shade under a pale brow.
			float r = length(vec2(ru / 21.0, ry / 17.0));
			if (r < 1.0) {
				col = mix(vec3(0.42, 0.18, 0.14), vec3(0.15, 0.06, 0.09), smoothstep(0.1, 0.9, ry / 17.0 / sqrt(max(1.0 - ru * ru / 441.0, 0.05)))) * (0.85 + 0.3 * grain) * grained;
			} else if (r < 1.2) {
				col = vec3(0.90, 0.56, 0.34) * (0.85 + 0.3 * grain);
			}
		} else if (kind == 4) {
			// Beds of another colour: cream over maroon.
			float w = u / 100.0;
			float bend = sin(u / 23.0) * 0.9;
			if (abs(w) < 1.0) {
				float thick = sqrt(1.0 - w * w);
				if (abs(ry - 8.0 - bend) < 2.4 * thick) {
					col = vec3(0.92, 0.76, 0.56) * (0.85 + 0.25 * grain) * grained;
				} else if (abs(ry - 4.0 - bend) < 1.8 * thick) {
					col = vec3(0.46, 0.19, 0.21) * (0.85 + 0.3 * grain) * grained;
				}
			}
		} else if (kind == 5) {
			// A seep line and what grows under it.
			float line = 11.0 + sin(u / 9.0) * 1.3;
			float hang = 3.0 + 9.0 * pow(facet(vec2(u / 3.4, 9.0)), 2.0);
			if (abs(ru) < 34.0 && ry < line && ry > line - hang * (1.0 - u * u / 1500.0)) {
				col = mix(vec3(0.16, 0.24, 0.09), vec3(0.42, 0.50, 0.17), facet(wp.xy / 1.4 + 5.0));
			} else if (abs(ru) < 40.0 && abs(ry - line - 0.8) < 0.9) {
				col = vec3(0.20, 0.08, 0.09);
			} else if (abs(ru) < 26.0 && ry < line) {
				col = mix(col, vec3(0.14, 0.08, 0.08), 0.45);
			}
		}
	}
	return col;
}

// The wall's rock by the metres along the road (at.x) and over its floor.
vec3 wall_rock(vec2 at, float rock, float tone, float dist) {
	float u = at.x;
	float v = at.y;
	float fine = 1.0 - smoothstep(70.0, 220.0, dist);
	if (rock < 0.135) {
		// The talus: broken stone of many sizes under red dust, finer and paler
		// towards its foot, where sand has blown against it.
		float lump = facet(vec2(u / 1.3, v / 0.8) + 3.0);
		float small = facet(vec2(u / 0.42, v / 0.3));
		vec3 col = vec3(0.68, 0.37, 0.25);
		col = mix(col, vec3(0.58, 0.29, 0.22), step(0.6, lump));
		col = mix(col, vec3(0.76, 0.46, 0.31), step(lump, 0.36));
		col *= 1.0 - 0.14 * step(0.68, small) * step(0.5, v) * fine;
		// Grit on the level, where it has run out.
		col = mix(col, vec3(0.62, 0.31, 0.22), step(0.73, facet(vec2(u / 0.55, v / 0.4) + 17.0)) * fine);
		return mix(mix(vec3(0.80, 0.45, 0.28), vec3(0.74, 0.40, 0.25), step(0.55, facet(vec2(u / 1.1, 3.0)))),
				col, smoothstep(0.05, 0.45, v + (facet(vec2(u / 2.0, 7.0)) - 0.5) * 0.9));
	}
	if (rock > 0.175) {
		// Soft beds: thin, level, each its own colour, the hard ones standing
		// out pale; rubble at the very foot.
		float y = v + (vnoise(vec2(u / 23.0, 4.0)) - 0.5) * 1.6 + (vnoise(vec2(u / 4.0, v / 3.0)) - 0.5) * 0.5;
		float bed = floor(y / 0.9);
		float pick = hash21(vec2(bed, 11.0));
		vec3 col = pick < 0.34 ? vec3(0.60, 0.31, 0.27) : pick < 0.62 ? vec3(0.70, 0.38, 0.27)
				: pick < 0.82 ? vec3(0.54, 0.29, 0.29) : vec3(0.76, 0.54, 0.40);
		col *= 1.0 - 0.28 * step(fract(y / 0.9), 0.16) * fine;
		// Joints break every bed into blocks of its own length.
		float run = (u + hash21(vec2(bed, 5.0)) * 9.0 + vnoise(vec2(u / 1.7, y * 1.3)) * 2.5) / (4.0 + 8.0 * hash21(vec2(bed, 3.0)));
		col *= 0.91 + 0.18 * hash21(vec2(floor(run), bed));
		col *= 1.0 - 0.3 * step(fract(run), 0.03) * step(0.5, hash21(vec2(floor(run), bed + 7.0))) * fine;
		col *= 0.9 + 0.2 * step(0.5, facet(vec2(u / 2.1, y / 0.9)));
		return col;
	}
	// The massive bed: one rock from foot to brow, in broad soft patches.
	vec3 col = mix(vec3(0.68, 0.36, 0.26), vec3(0.74, 0.43, 0.30), step(0.52, facet(vec2(u / 7.0, v / 11.0))));
	col = mix(col, vec3(0.62, 0.31, 0.26), step(0.62, facet(vec2(u / 4.0, v / 17.0) + 5.0)));
	col *= 0.86 + 0.3 * tone;
	// Pale scars where a sheet has come away.
	float scar = facet(vec2(u / 3.6, v / 8.0) + 11.0) * 0.8 + facet(vec2(u / 0.9, v / 1.8)) * 0.2;
	col = mix(col, vec3(0.83, 0.55, 0.38), step(0.77, scar));
	// Desert varnish: long dark runs hanging from the brow, of every width.
	float sway = (vnoise(vec2(u / 3.0, v / 9.0)) - 0.5) * 0.9;
	float broad = vnoise(vec2((u + sway) / 4.3, v / 60.0 + 3.0));
	float thin = vnoise(vec2((u + sway) / 0.9, v / 24.0));
	float foot = 3.0 + 26.0 * vnoise(vec2(u / 6.0, 8.0));
	float run = step(0.6, broad * 0.75 + thin * 0.25) * step(foot - 3.0 * thin, v);
	col = mix(col, vec3(0.37, 0.20, 0.21), run * 0.85);
	col = mix(col, vec3(0.27, 0.15, 0.18), run * step(0.66, thin) * fine);
	col = mix(col, vec3(0.48, 0.25, 0.23), (1.0 - run) * step(0.74, thin) * step(0.45, broad) * fine * 0.8);
	// Upright cracks, none of them from foot to top.
	float w = fwidth(u) + 0.02;
	float t = (u + sway * 1.6 + (vnoise(vec2(u / 2.0, v / 2.5)) - 0.5) * 0.35) / 2.3;
	float line = 1.0 - smoothstep(0.02, 0.02 + w / 2.3, abs(fract(t) - 0.5));
	line *= step(0.52, vnoise(vec2(floor(t) * 3.7, v / 9.0)));
	col *= 1.0 - 0.42 * line * clamp(1.5 - w * 1.4, 0.0, 1.0) * fine;
	// Close to the eye the face is pitted.
	col *= 1.0 - 0.12 * step(0.74, vnoise(vec2(u / 0.5, v / 0.7))) * step(0.5, vnoise(vec2(u / 2.0, v / 3.0))) * (1.0 - smoothstep(20.0, 60.0, dist));
	return col;
}

// A gorge wall at some distance: upright ribs of two tones, varnish run down
// them, cracks that stop and start, here and there a bedding break. It runs
// along the face, whichever way that looks.
vec3 gorge_rock(vec3 col, vec3 at, vec3 n, float dist) {
	float q = dot(at.xz, normalize(vec2(-n.z, n.x) + vec2(1e-4, 0.0)));
	// Which way along a face points must not flip the pattern.
	q = abs(n.z) > abs(n.x) ? at.x + at.z * 0.2 : at.z + at.x * 0.2;
	float sway = (vnoise(vec2(q / 9.0, at.y / 23.0)) - 0.5) * 4.0;
	float rib = facet(vec2((q + sway) / 11.0, at.y / 90.0));
	col *= rib > 0.58 ? 1.13 : rib < 0.36 ? 0.88 : 1.0;
	float close = 1.0 - smoothstep(500.0, 1400.0, dist);
	float run = step(0.62, vnoise(vec2((q + sway) / 5.5, at.y / 140.0)) * 0.75 + vnoise(vec2((q + sway) / 1.6, at.y / 45.0)) * 0.25);
	run *= smoothstep(0.35, 0.55, vnoise(vec2(q / 13.0, at.y / 37.0)));
	col *= 1.0 - 0.26 * run * close;
	float t = (q + sway * 1.5) / 6.0;
	float w = fwidth(t) + 0.001;
	float crack = (1.0 - smoothstep(0.025, 0.025 + w, abs(fract(t) - 0.5))) * step(0.5, vnoise(vec2(floor(t) * 3.7, at.y / 19.0)));
	col *= 1.0 - 0.3 * crack * clamp(1.5 - w * 4.0, 0.0, 1.0);
	float y = at.y + (vnoise(vec2(q / 40.0, 3.0)) - 0.5) * 14.0 + (vnoise(vec2(q / 7.0, 5.0)) - 0.5) * 2.5;
	float bed = step(fract(y / 17.0), 0.07) * step(0.45, vnoise(vec2(q / 31.0, floor(y / 17.0))));
	col *= 1.0 - 0.2 * bed * close;
	return col;
}

// The big forms of a wall too far for its blocks: columns, each turned its own
// way to the sun in two faces, a cleft of shade between them, and a ledge or
// two at heights of their own. `size` scales them.
vec3 buttresses(vec3 col, vec3 at, vec3 n, float size, inout vec3 turned) {
	float q = abs(n.z) > abs(n.x) ? at.x + at.z * 0.2 : at.z + at.x * 0.2;
	float t = (q + (vnoise(vec2(q / 37.0, 5.0)) - 0.5) * 26.0 + (vnoise(vec2(q / 9.0, at.y / 31.0)) - 0.5) * 7.0) / (19.0 * size);
	float cell = floor(t);
	float across = fract(t);
	float ridge = 0.3 + 0.4 * hash21(vec2(cell, 3.0));
	float turn = (hash21(vec2(cell, 7.0)) - 0.5) * 0.7 + (across < ridge ? -0.75 : 0.75);
	float c = cos(turn);
	float s = sin(turn);
	turned = normalize(vec3(c * n.x - s * n.z, n.y, s * n.x + c * n.z));
	float w = fwidth(t) + 0.001;
	float seen = clamp(1.5 - w * 6.0, 0.0, 1.0);
	float cleft = 1.0 - smoothstep(0.04, 0.04 + w, min(across, 1.0 - across));
	col *= 1.0 - 0.38 * cleft * seen * step(0.3, hash21(vec2(floor(t + 0.5), 11.0)));
	float level = (at.y + hash21(vec2(cell, 13.0)) * 60.0 + (vnoise(vec2(q / 11.0, 1.0)) - 0.5) * 4.0) / (38.0 * size);
	float rise = fract(level);
	col = mix(col, col * 1.35 + vec3(0.04, 0.02, 0.01), step(rise, 0.07) * seen);
	col *= 1.0 - 0.3 * step(0.9, rise) * seen;
	col *= 0.9 + 0.2 * hash21(vec2(cell, floor(level)));
	return col;
}

void fragment() {
	vec3 to_eye = CAMERA_POSITION_WORLD - wp;
	vec3 n = normalize(cross(dFdx(wp), dFdy(wp)));
	if (dot(n, to_eye) < 0.0) {
		n = -n;
	}
	float dist = length(to_eye);
	float near = 1.0 - smoothstep(35.0, 90.0, dist);
	float flat_ = smoothstep(0.72, 0.86, n.y);
	// Where dirt meets bare rock the edge is ragged.
	float kind = COLOR.r;
	if (flat_ > 0.5 && kind > 0.3 && wp.y < 60.0) {
		kind += (facet(wp.xz / 1.9) - 0.5) * 0.55;
	}
	// And broadly so round the mesa's lip, where the dirt gives out.
	bool mesa_top = wp.y > 326.0 && flat_ > 0.5;
	if (mesa_top && kind < 0.99) {
		kind += (facet(wp.xz / 3.1) - 0.5) * 0.9 + (facet(wp.xz / 13.0 + 4.0) - 0.5) * 1.1;
	}
	// Only at the White Rim's own height: elsewhere it is a blend of the two.
	bool rim = kind > 0.25 && kind <= 0.75 && wp.y < 9.0 && wp.y > -14.0;
	bool joints = dist < (wp.y < -62.0 ? 900.0 : 2200.0);
	// Down in the gorge the big faces have joints of their own (below).
	bool gorge_face = wp.y < -62.0 && flat_ < 0.5;
	// So have the faces of the hill and the slopes over the bench by the
	// overlook.
	bool hill_face = wp.x > 440.0 && wp.x < 2100.0 && wp.z > 1150.0 && wp.y > 12.0 && wp.y < 140.0 && flat_ < 0.6
			&& !(COLOR.g > 0.2 && COLOR.g < 0.4 && COLOR.r > 0.1 && COLOR.r < 0.25);
	vec3 col = strata(wp, 1.0 - flat_, near, rim, joints && !gorge_face && !hill_face);
	// Which way the rock's big forms turn the light.
	vec3 turned = n;
	if (gorge_face || hill_face) {
		if (gorge_face) {
			col = gorge_rock(col, wp, n, dist);
		}
		col = buttresses(col, wp, n, gorge_face ? 1.0 : 1.3, turned);
		if (hill_face) {
			// Near enough to show its beds: tones of their own, ragged, over a
			// foot of fallen stuff.
			float q = wp.x + wp.z * 0.4;
			float y = wp.y + (vnoise(vec2(q / 29.0, 4.0)) - 0.5) * 7.0 + (vnoise(vec2(q / 6.0, 8.0)) - 0.5) * 1.5;
			float bed = hash21(vec2(floor(y / 5.5), 21.0));
			col = mix(col, bed > 0.66 ? vec3(0.80, 0.47, 0.32) : bed > 0.33 ? vec3(0.66, 0.31, 0.23) : vec3(0.52, 0.24, 0.22), 0.6);
			col *= 1.3 * (1.0 - 0.25 * step(fract(y / 5.5), 0.1) * (1.0 - smoothstep(200.0, 500.0, dist)));
			col *= 1.0 - 0.14 * step(0.62, facet(vec2(q / 4.0, y / 2.5)));
		}
	}
	if (kind > 0.75 && flat_ > 0.5) {
		// Red dirt, broad patches of darker crust, and pale slickrock showing
		// through in slabs.
		vec2 p = wp.xz;
		float broad = facet(p / 38.0) * 0.7 + facet(p / 11.0) * 0.3;
		col = broad > 0.55 ? vec3(0.75, 0.37, 0.22) : vec3(0.78, 0.40, 0.24);
		// Dark knobbly crust in small patches.
		float crust = dist < 200.0 ? step(0.66, facet(p / 4.5 + 31.0)) * step(0.45, facet(p / 0.9)) : 0.0;
		col = mix(col, vec3(0.65, 0.31, 0.21), crust * (1.0 - smoothstep(60.0, 200.0, dist)));
		// Its edge broken finely too, or slivers of dirt stand in it as lines.
		float slab = facet(p / 15.0 + 3.0) * 0.75 + facet(p / 3.5) * 0.25 + (facet(p / 0.8) - 0.5) * 0.05 * near;
		// More bare rock near the road.
		if (slab > 0.66 - 0.08 * COLOR.g && wp.y < 60.0) {
			float tone = 0.0;
			float crack = dist < 250.0 ? plates(p, 2.6, tone) : 0.0;
			vec3 bare = slab > 0.69 - 0.08 * COLOR.g ? vec3(0.86, 0.66, 0.48) + tone * 0.09 : vec3(0.76, 0.50, 0.35);
			bare *= 1.0 - 0.28 * crack * near;
			col = mix(col, bare, 1.0 - 0.6 * smoothstep(120.0, 600.0, dist));
		}
		// Grit near the eye.
		col *= 1.0 - 0.22 * near * step(0.78, vnoise(p / 0.45)) * step(0.5, vnoise(p / 3.0));
		col = mix(col, vec3(0.80, 0.43, 0.26), COLOR.g * 0.6);
		if (wp.y > 12.0 && wp.y < 334.0) {
			col = mix(col, vec3(0.90, 0.64, 0.45), smoothstep(150.0, 500.0, dist));
		}
	} else if (rim && flat_ > 0.5) {
		// The lip: bare rock in plates, with grit lying in places.
		float tone = 0.0;
		float crack = dist < 500.0 ? plates(wp.xz, 3.4, tone) : 0.0;
		col = vec3(0.90, 0.75, 0.57) + tone * 0.13;
		col = mix(col, vec3(0.83, 0.62, 0.45), step(0.62, facet(wp.xz / 5.0 + 2.0)));
		col *= 1.0 - 0.25 * crack;
		col *= 1.0 - 0.2 * near * step(0.8, facet(wp.xz / 0.4)) * step(0.5, facet(wp.xz / 2.0));
	} else if (mesa_top) {
		// Bare rock at the mesa's edge: cracked plates, pale and tan, with red
		// dust blown across them.
		float tone = 0.0;
		float crack = dist < 500.0 ? plates(wp.xz, 3.0, tone) : 0.0;
		col = vec3(0.82, 0.61, 0.44) + tone * 0.2;
		col = mix(col, vec3(0.88, 0.71, 0.52), step(0.63, facet(wp.xz / 8.0 + 2.0)));
		col = mix(col, vec3(0.75, 0.40, 0.25), step(0.6, facet(wp.xz / 4.3 + 7.0) * 0.6 + facet(wp.xz / 1.3) * 0.4));
		col *= 1.0 - 0.3 * crack;
	} else if (flat_ > 0.0) {
		// Dust on the tops of ledges.
		col = mix(col, col * 1.13 + vec3(0.03), flat_);
	}
	// The ledges under the overlook: joints and crust on the treads; and the
	// hill's faces in blocks of several tones.
	if (wp.x > 440.0 && wp.x < 2100.0 && wp.z > 1150.0 && wp.y > 12.0 && wp.y < 90.0 && COLOR.r < 0.25) {
		if (flat_ > 0.5) {
			float tone = 0.0;
			float crack = dist < 250.0 ? plates(wp.xz, 1.8, tone) : 0.0;
			col *= (0.93 + tone * 0.35) * (1.0 - 0.3 * crack);
			col *= 1.0 - 0.18 * step(0.66, facet(wp.xz / 1.1 + 7.0)) * near;
		}
	}
	// Broad treads of the shelf's ledges: broken rock, not a painted panel.
	if (COLOR.g > 0.2 && COLOR.g < 0.4 && COLOR.r < 0.25 && flat_ >= 0.5) {
		float tone = 0.0;
		float crack = dist < 200.0 ? plates(wp.xz, 2.2, tone) : 0.0;
		col *= (0.74 + tone * 0.4 + 0.25 * facet(wp.xz / 5.0)) * (1.0 - 0.35 * crack);
	}
	// The river's flat shore: sand in patches and ripples, gravel, dried silt.
	// It runs back up the low flats behind, ragged.
	if (wp.y < -269.0 + (facet(wp.xz / 9.0) - 0.5) * 2.0 && flat_ > 0.5 && COLOR.r < 0.25 && COLOR.a > 0.9) {
		vec2 p = wp.xz;
		float broad = facet(p / 14.0) * 0.65 + facet(p / 4.0 + 5.0) * 0.35;
		col = broad > 0.56 ? vec3(0.76, 0.60, 0.41) : broad > 0.42 ? vec3(0.69, 0.52, 0.36) : vec3(0.58, 0.43, 0.31);
		float ripple = sin(p.x * 1.9 + p.y * 0.7 + vnoise(p / 6.0) * 9.0);
		col *= 1.0 - 0.13 * step(0.6, ripple) * step(0.45, facet(p / 9.0 + 2.0)) * (1.0 - smoothstep(40.0, 160.0, dist));
		float tone = 0.0;
		float crack = dist < 120.0 ? plates(p, 1.3, tone) : 0.0;
		col *= 1.0 - 0.25 * crack * step(broad, 0.42);
		col *= 1.0 - 0.3 * step(0.8, vnoise(p / 0.35)) * step(0.62, vnoise(p / 3.5)) * (1.0 - smoothstep(30.0, 80.0, dist));
		// The water's edge wanders: the mesh meets the river in straight lines,
		// so the last hand's breadth of ground is painted as its shallows.
		float lap = -276.55 + (vnoise(p / 5.0) - 0.5) * 0.9 + (vnoise(p / 1.4) - 0.5) * 0.25;
		float wet = step(COLOR.a, 0.975) * step(-277.6, wp.y);
		col *= 1.0 - 0.22 * step(wp.y, lap + 0.35) * wet;
		col = mix(col, vec3(0.55, 0.54, 0.39), step(wp.y, lap) * wet);
	}
	// The shelf road's own faces: beds of unequal tone, with pale hard ledges.
	if (COLOR.g > 0.2 && COLOR.g < 0.4 && COLOR.r < 0.25 && flat_ < 0.5) {
		float q = wp.x + wp.z * 0.55;
		float y = wp.y + (vnoise(vec2(q / 31.0, 2.0)) - 0.5) * 3.0;
		// Beds of blocks: each bed its own height of tone, broken by upright
		// joints that do not line up from one bed to the next.
		float row = floor(y / 3.0);
		float run = (q + vnoise(vec2(row, 9.0)) * 23.0 + vnoise(vec2(q / 9.0, row)) * 3.0) / (3.5 + 4.0 * vnoise(vec2(row, 3.0)));
		col *= 0.78 + 0.5 * vnoise(vec2(floor(run) * 7.3, row * 3.1));
		if (dist < 160.0) {
			col *= 1.0 - 0.35 * max(step(fract(run), 0.05), step(fract(y / 3.0), 0.07));
		}
		col = mix(col, vec3(0.80, 0.50, 0.34), step(0.82, fract(y / 9.0)) * step(0.35, facet(vec2(q / 13.0, floor(y / 9.0)))));
		col = mix(col, vec3(0.30, 0.12, 0.12), step(fract(y / 9.0), 0.07));
	}
	// A cliff beside the road (wall.gd).
	bool cliff = COLOR.g > 0.2 && COLOR.g < 0.4 && COLOR.r > 0.1 && COLOR.r < 0.25;
	if (cliff) {
		col = wall_rock(UV, COLOR.r, COLOR.a, dist);
		// Dust lies on its ledges and on the fallen slabs.
		// On the talus and the floor beside it, dirt lies in patches with stones
		// showing, not in one sheet.
		float lies = COLOR.r < 0.135 ? step(0.45, facet(wp.xz / 1.7)) * 0.7 + 0.3 * step(0.6, facet(wp.xz / 0.45)) : 1.0;
		col = mix(col, vec3(0.80, 0.48, 0.32), 0.55 * smoothstep(0.55, 0.85, n.y) * lies);
		if (COLOR.r < 0.135 && n.y > 0.7) {
			// The floor under the cliff: darker drifts, and stones too small to
			// stand up.
			col *= 1.0 - 0.16 * step(0.6, facet(wp.xz / 2.3 + 5.0));
			col *= 1.0 - 0.3 * step(0.74, facet(wp.xz / 0.45 + 11.0)) * step(0.45, facet(wp.xz / 1.9)) * (1.0 - smoothstep(35.0, 110.0, dist));
		}
	}
	// Fresh cuts down in the gorge catch what light there is.
	if (wp.y < -62.0 && COLOR.b > 0.5) {
		col *= vec3(1.3, 1.2, 1.12);
	}
	// Loose slabs of pale cap rock.
	if (COLOR.a < 0.4) {
		// Leaves: two greens, lighter on top.
		col = (COLOR.a < 0.3 ? vec3(0.42, 0.50, 0.20) : vec3(0.55, 0.56, 0.22)) * (0.75 + 0.4 * max(n.y, 0.0));
	} else if (COLOR.a < 0.5) {
		float tone = 0.0;
		float crack = dist < 300.0 ? plates(wp.xz, 2.2, tone) : 0.0;
		col = flat_ > 0.5 ? vec3(0.88, 0.70, 0.52) + tone * 0.1 : vec3(0.66, 0.43, 0.31);
		col *= 1.0 - 0.25 * crack;
	}
	// A shelf road is cut into the wall: fresh broken rock over it, darkest
	// where it meets the road, and the rubble of the cut tipped below.
	float q = wp.x + wp.z * 0.55;
	if (COLOR.b > 0.5) {
		float stone = facet(vec2(q / 2.3, wp.y / 1.6));
		col *= mix(vec3(0.76, 0.66, 0.63), vec3(0.92, 0.82, 0.76), step(0.5, stone) * (1.0 - smoothstep(300.0, 700.0, dist)));
		col *= 1.0 - 0.32 * step(0.87, COLOR.b + (facet(vec2(q / 3.1, wp.y / 2.0)) - 0.5) * 0.09);
	} else if (COLOR.b > 0.14) {
		vec3 rubble = wp.y > 315.0 ? vec3(0.66, 0.47, 0.34) : wp.y < 9.0 && wp.y > -12.5 ? vec3(0.76, 0.58, 0.43) : vec3(0.68, 0.33, 0.22);
		col = mix(rubble, rubble * 1.22, step(0.56, facet(vec2(q / 2.4, wp.y / 1.7))));
		col *= 1.0 - 0.24 * step(0.66, facet(vec2(q / 1.1, wp.y / 0.8))) * (1.0 - smoothstep(60.0, 300.0, dist));
	}
	// Down by the river a wall stands on its own scree, and hard beds run
	// along it as lit ledges.
	if (wp.y < -200.0 && flat_ < 0.85 && COLOR.r < 0.05 && COLOR.b < 0.03 && COLOR.a > 0.9 && !(COLOR.g > 0.2 && COLOR.g < 0.4)) {
		float q = wp.x + wp.z * 0.7;
		float top = -268.0 + vnoise(vec2(q / 23.0, 3.0)) * 16.0 + (vnoise(vec2(q / 5.0, 7.0)) - 0.5) * 4.0;
		if (wp.y < top) {
			// Fans of it, each its own tone, with the larger stones showing near.
			float fan = facet(vec2(q / 11.0, wp.y / 37.0));
			col = fan > 0.55 ? vec3(0.66, 0.37, 0.27) : fan > 0.4 ? vec3(0.60, 0.32, 0.24) : vec3(0.54, 0.29, 0.23);
			col *= 1.0 - 0.16 * step(0.66, facet(wp.xz / 1.3 + wp.y)) * (1.0 - smoothstep(60.0, 200.0, dist));
			col *= 1.0 + 0.12 * step(0.72, facet(vec2(q / 2.6, wp.y / 1.8 + 4.0)));
			col *= 1.0 - 0.12 * step(wp.y, -272.0 + vnoise(vec2(q / 7.0, 2.0)) * 2.0);
		} else {
			float y = (wp.y + (vnoise(vec2(q / 41.0, 9.0)) - 0.5) * 9.0) / 17.0;
			col = mix(col, vec3(0.78, 0.46, 0.32), step(fract(y), 0.07) * step(0.45, vnoise(vec2(q / 19.0, floor(y)))));
			col *= 1.0 - 0.3 * step(0.88, fract(y));
		}
	}
	col = painted(col);
	// The near wall's shadow lies across the first benches of the gorge.
	// Not on the river's flats: they open to the sky.
	if (wp.y < -62.0 && COLOR.g > 0.5 && COLOR.r < 0.9 && !(wp.y < -262.0 && flat_ > 0.5)) {
		col *= vec3(0.62, 0.56, 0.68);
	}
	col = canyon_light(lin(col), turned, wp);
	// A loose stone has the whole bright floor about it: no face of it goes dark.
	if (COLOR.b > 0.03 && COLOR.b < 0.1 && cliff) {
		col *= mix(1.6, 1.08, smoothstep(-0.2, 0.6, dot(n, normalize(light_dir))));
	}
	if (cliff || gorge_face) {
		// A warm sun on red rock at hand would burn: the walls across the river
		// are seen through air, and this one must sit with them.
		float warm = clamp((light_tint.r - light_tint.b) * 0.8, 0.0, 0.36);
		col = mix(col, vec3(dot(col, vec3(0.3, 0.55, 0.15))), warm);
		col *= 1.0 - 0.3 * warm;
	}
	ALBEDO = canyon_air(col, wp, CAMERA_POSITION_WORLD);
}
