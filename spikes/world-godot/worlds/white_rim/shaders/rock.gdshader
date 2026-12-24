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
				col = mix(vec3(0.36, 0.14, 0.11), vec3(0.11, 0.04, 0.07), smoothstep(0.1, 0.9, ry / 17.0 / sqrt(max(1.0 - ru * ru / 441.0, 0.05)))) * (0.85 + 0.3 * grain);
			} else if (r < 1.2) {
				col = vec3(0.90, 0.56, 0.34) * (0.85 + 0.3 * grain);
			}
		} else if (kind == 3) {
			// Rubble spilt from a notch, down to the road.
			float half_w = 3.0 + max(27.0 - ry, 0.0) * 1.4;
			if (ry < 29.0 && abs(ru) < half_w) {
				float stone = facet(wp.xy / 1.3 + 31.0);
				col = mix(vec3(0.62, 0.36, 0.24), vec3(0.96, 0.70, 0.48), stone) * (abs(ru) > half_w - 2.0 ? 0.6 : 1.0) * (lit * 0.6 + 0.4);
			} else if (ry >= 26.0 && abs(ru + (ry - 26.0) * 0.3) < 3.0) {
				col *= 0.45;
			}
		} else if (kind == 4) {
			// Beds of another colour: cream over maroon.
			float w = u / 100.0;
			float bend = sin(u / 23.0) * 0.9;
			if (abs(w) < 1.0) {
				float thick = sqrt(1.0 - w * w);
				if (abs(ry - 8.0 - bend) < 2.4 * thick) {
					col = vec3(0.92, 0.76, 0.56) * (0.85 + 0.25 * grain) * lit;
				} else if (abs(ry - 4.0 - bend) < 1.8 * thick) {
					col = vec3(0.40, 0.14, 0.18) * (0.85 + 0.3 * grain) * lit;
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
	// Only at the White Rim's own height: elsewhere it is a blend of the two.
	bool rim = kind > 0.25 && kind <= 0.75 && wp.y < 9.0 && wp.y > -14.0;
	bool joints = dist < (wp.y < -62.0 ? 900.0 : 2200.0);
	vec3 col = strata(wp, 1.0 - flat_, near, rim, joints);
	if (kind > 0.75 && flat_ > 0.5) {
		// Red dirt, broad patches of darker crust, and pale slickrock showing
		// through in slabs.
		vec2 p = wp.xz;
		float broad = facet(p / 38.0) * 0.7 + facet(p / 11.0) * 0.3;
		col = broad > 0.55 ? vec3(0.75, 0.37, 0.22) : vec3(0.78, 0.40, 0.24);
		// Dark knobbly crust in small patches.
		float crust = dist < 200.0 ? step(0.66, facet(p / 4.5 + 31.0)) * step(0.45, facet(p / 0.9)) : 0.0;
		col = mix(col, vec3(0.65, 0.31, 0.21), crust * (1.0 - smoothstep(60.0, 200.0, dist)));
		float slab = facet(p / 15.0 + 3.0) * 0.75 + facet(p / 3.5) * 0.25;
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
		} else {
			float q = wp.x + wp.z * 0.55;
			col *= 1.15 + 0.5 * facet(vec2(q / 8.0, wp.y / 2.4));
			col = mix(col, vec3(0.80, 0.48, 0.32), step(0.66, facet(vec2(q / 17.0, wp.y / 1.3 + 9.0))));
		}
	}
	// Broad treads of the shelf's ledges: broken rock, not a painted panel.
	if (COLOR.g > 0.2 && COLOR.g < 0.4 && COLOR.r < 0.25 && flat_ >= 0.5) {
		float tone = 0.0;
		float crack = dist < 200.0 ? plates(wp.xz, 2.2, tone) : 0.0;
		col *= (0.74 + tone * 0.4 + 0.25 * facet(wp.xz / 5.0)) * (1.0 - 0.35 * crack);
	}
	// The river's flat shore: sand in patches and ripples, gravel, dried silt.
	if (wp.y < -272.5 && flat_ > 0.5 && COLOR.r < 0.25 && COLOR.a > 0.9) {
		vec2 p = wp.xz;
		float broad = facet(p / 14.0) * 0.65 + facet(p / 4.0 + 5.0) * 0.35;
		col = broad > 0.56 ? vec3(0.76, 0.60, 0.41) : broad > 0.42 ? vec3(0.69, 0.52, 0.36) : vec3(0.58, 0.43, 0.31);
		float ripple = sin(p.x * 1.9 + p.y * 0.7 + vnoise(p / 6.0) * 9.0);
		col *= 1.0 - 0.13 * step(0.6, ripple) * step(0.45, facet(p / 9.0 + 2.0)) * (1.0 - smoothstep(40.0, 160.0, dist));
		float tone = 0.0;
		float crack = dist < 120.0 ? plates(p, 1.3, tone) : 0.0;
		col *= 1.0 - 0.25 * crack * step(broad, 0.42);
		col *= 1.0 - 0.3 * step(0.8, vnoise(p / 0.35)) * step(0.62, vnoise(p / 3.5)) * (1.0 - smoothstep(30.0, 80.0, dist));
		col *= 1.0 - 0.24 * step(wp.y, -276.5 + (vnoise(p / 7.0) - 0.5) * 0.7);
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
	col = painted(col);
	// The near wall's shadow lies across the first benches of the gorge.
	if (wp.y < -62.0 && COLOR.g > 0.5 && COLOR.r < 0.9) {
		col *= vec3(0.62, 0.56, 0.68);
	}
	col = canyon_light(lin(col), n, wp);
	ALBEDO = canyon_air(col, wp, CAMERA_POSITION_WORLD);
}
