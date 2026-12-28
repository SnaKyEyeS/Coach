shader_type spatial;
render_mode unshaded;
// The land. Vertex colour: r woodland, g roadside, b bank slope, a canopy.

#include "../../../core/shaders/noise.gdshaderinc"
#include "tnoise.gdshaderinc"
#include "coins.gdshaderinc"

uniform sampler2D fields : filter_nearest;
uniform float field_size = 105.0;
uniform vec3 crop_0 : source_color;
uniform vec3 crop_1 : source_color;
uniform vec3 crop_2 : source_color;
uniform vec3 crop_3 : source_color;
uniform vec3 verge : source_color;
uniform vec3 bank : source_color;
uniform vec3 litter : source_color;
uniform vec3 hedge : source_color;
uniform vec3 soil : source_color;
uniform vec3 soil_2 : source_color;
uniform vec3 pebble : source_color;
uniform vec3 shade_tint : source_color;
uniform vec3 sun_tint : source_color;
uniform vec3 to_sun;

// Shadows of the standing trees, painted from where they stand (world.gd).
uniform sampler2D shade_map : hint_default_black, filter_linear;
uniform vec4 shade_area = vec4(0.0, 0.0, 1.0, 1.0);  // x, z, 1/width, 1/depth
// Alpine meadow instead of farmed fields: crop_0..3 are its greens.
uniform bool meadow = false;
// Above this height (world y) the turf breaks up into stones.
uniform float scree_from = 1e6;
uniform vec3 scree : source_color;
uniform vec3 drift_0 : source_color;
uniform vec3 drift_1 : source_color;
uniform vec3 drift_2 : source_color;

varying vec3 world;
varying float slope_light;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	slope_light = dot(NORMAL, to_sun) - to_sun.y;
}

vec3 crop(float k) {
	return k < 0.34 ? crop_0 : k < 0.62 ? crop_1 : k < 0.84 ? crop_2 : crop_3;
}

void fragment() {
	float dist = length(world - CAMERA_POSITION_WORLD);
	vec2 p = world.xz / field_size;
	ivec2 c = ivec2(floor(p));
	float f1 = 1e9;
	float f2 = 1e9;
	vec2 p1 = vec2(0.0);
	vec2 p2 = vec2(0.0);
	vec4 cell = vec4(0.0);
	// Under the verge or the woodland litter neither fields nor meadow show.
	bool open_land = COLOR.g < 0.995 && COLOR.r < 0.995;
	for (int j = -1; j <= 1 && !meadow && open_land; j++) {
		for (int i = -1; i <= 1; i++) {
			ivec2 n = c + ivec2(i, j);
			vec4 t = texelFetch(fields, ivec2(((n.x % 64) + 64) % 64, ((n.y % 64) + 64) % 64), 0);
			vec2 q = vec2(n) + 0.15 + 0.7 * t.rg;
			float d = dot(p - q, p - q);
			if (d < f1) {
				f2 = f1;
				p2 = p1;
				f1 = d;
				p1 = q;
				cell = t;
			} else if (d < f2) {
				f2 = d;
				p2 = q;
			}
		}
	}
	vec3 col = vec3(0.0);
	if (open_land) {
		if (!meadow) {
			float edge = (f2 - f1) / (2.0 * distance(p1, p2)) * field_size;
			col = crop(cell.b) * (0.93 + 0.14 * cell.a);
			// Drill rows and the soft shadow under each hedge line.
			float a = cell.a * 6.283;
			float row = sin(dot(world.xz, vec2(cos(a), sin(a))) * 2.0);
			col *= 1.0 + smoothstep(-0.3, 0.3, row) * (cell.b > 0.62 ? 0.17 : 0.06) * (1.0 - smoothstep(150.0, 600.0, dist));
			col = mix(hedge, col, smoothstep(1.6, 4.0, edge));
		}
	}
	col *= 0.9 + 0.2 * smoothstep(0.4, 0.6, tnoise(world.xz * 0.02));
	col *= 1.0 + clamp(slope_light, -0.4, 0.4) * 0.14;
	if (meadow && open_land) {
		// No fields and no hedges: broad patches of green, damp hollows, grazed
		// pale places, and wide soft drifts of flowers.
		vec2 bend = vec2(tnoise(world.xz * 0.05), tnoise(world.xz * 0.05 + 7.0)) * 14.0;
		float broad = tnoise((world.xz + bend) * 0.028);
		col = mix(crop_1, crop_0, smoothstep(0.3, 0.42, broad));
		col = mix(col, crop_2, smoothstep(0.62, 0.68, tnoise((world.xz - bend) * 0.047 + 13.0)));
		col = mix(col, crop_3, smoothstep(0.66, 0.74, tnoise((world.xz + bend) * 0.071 + 31.0)));
		// Hummocks, painted: a lit side and a shaded side.
		vec2 q = world.xz * 0.16;
		float lift = tnoise(q + vec2(0.35, -0.3)) - tnoise(q);
		col *= 1.0 + smoothstep(0.03, 0.14, lift) * 0.14 - smoothstep(0.03, 0.14, -lift) * 0.13;
		float far = 1.0 - smoothstep(120.0, 500.0, dist);
		for (int k = 0; k < 3 && far > 0.0; k++) {
			float at = float(k) * 41.0;
			float area = smoothstep(0.6, 0.72, tnoise((world.xz + bend * 1.7) * vec2(0.035, 0.05) + at));
			// Heads near the eye, a tint further off.
			float dot_ = 0.0;
			if (dist < 70.0) {
				dot_ = step(0.7, tnoise(world.xz * 3.4 + at)) * (1.0 - smoothstep(30.0, 70.0, dist));
			}
			vec3 flower = k == 0 ? drift_0 : k == 1 ? drift_1 : drift_2;
			col = mix(col, flower, area * max(dot_ * 0.85, smoothstep(25.0, 80.0, dist) * 0.3) * far);
		}
		float high = 0.0;
		if (world.y > scree_from - 23.0) {
			high = smoothstep(scree_from - 8.0, scree_from + 22.0, world.y + (tnoise(world.xz * 0.03) - 0.5) * 30.0);
		}
		if (high > 0.0) {
			// Thin yellowed turf, and tongues of stone running down through it.
			col = mix(col, col * vec3(1.25, 1.08, 0.82), high * 0.7);
			float tongue = tnoise(world.xz * vec2(0.085, 0.028) + bend * 0.02);
			float stones = step(0.7 - high * 0.3, tongue);
			float grain = step(0.55, tnoise(world.xz * 1.9)) * (1.0 - smoothstep(30.0, 80.0, dist));
			col = mix(col, scree * (0.86 + grain * 0.2 + step(0.68, tnoise(world.xz * 0.6)) * 0.1), stones * high);
		}
		// Cooler and paler with distance, before the fog takes over.
		col = mix(col, vec3(dot(col, vec3(0.3, 0.55, 0.15))) * vec3(0.85, 1.12, 1.25), smoothstep(60.0, 500.0, dist) * 0.3);
	}
	// Brush dabs: short flat strokes of a lighter and a darker tone.
	float near = 1.0 - smoothstep(25.0, 90.0, dist);
	float strokes = 0.0;
	if (near > 0.0) {
		strokes = (step(0.68, tnoise(world.xz * vec2(2.6, 5.0))) - step(0.7, tnoise(world.xz * vec2(5.5, 2.4) + 19.0))) * 0.22 * near;
	}
	vec3 roadside = mix(verge, bank, COLOR.b) * (1.0 + strokes + (smoothstep(0.45, 0.55, tnoise(world.xz * 0.5)) - 0.5) * 0.3);
	col = mix(col, litter * (1.0 + strokes * 1.5), COLOR.r);
	col = mix(col, roadside, COLOR.g);
	if (COLOR.b > 0.02) {
		// Bare earth in the banks. Its beds lie level, so the climbing lane
		// cuts across them and shows its own slope.
		float warp = tnoise(world.xz * 0.45) * 0.9 + tnoise(world.xz * 1.7 + world.y) * 0.45 + strokes * 0.6;
		float bed = fract(world.y * 1.15 + warp);
		vec3 earth = mix(soil, soil_2, step(0.55, bed));
		earth = mix(earth, soil * 0.55, step(0.9, bed));
		earth = mix(earth, pebble, step(0.76, tnoise(vec2(world.x + world.z, world.y * 1.8) * 6.5)));
		float bare = smoothstep(0.5, 0.58, tnoise(world.xz * 0.55 + world.y * 0.7 + 11.0) + strokes * 0.4);
		col = mix(col, earth, bare * smoothstep(0.15, 0.6, COLOR.b));
	}
	col *= mix(vec3(1.0), shade_tint, max(COLOR.a, COLOR.r));
	float cast = texture(shade_map, (world.xz - shade_area.xy) * shade_area.zw).r;
	cast *= 1.0 - smoothstep(140.0, 260.0, dist);
	col *= mix(vec3(1.0), shade_tint * vec3(0.9, 0.95, 1.02), cast);
	if (COLOR.a > 0.02 && dist < 70.0 && cast < 0.5) {
		col = mix(col, col * sun_tint, coins(world.xz * 1.5, TIME) * COLOR.a * near * (1.0 - COLOR.b) * 0.6);
	}
	ALBEDO = col;
}
