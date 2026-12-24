shader_type spatial;
render_mode unshaded;
// The land. Vertex colour: r woodland, g roadside, b bank slope, a canopy.

#include "res://core/shaders/noise.gdshaderinc"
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
uniform vec3 shade_tint : source_color;
uniform vec3 sun_tint : source_color;
uniform vec3 to_sun;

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
	for (int j = -1; j <= 1; j++) {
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
	float edge = (f2 - f1) / (2.0 * distance(p1, p2)) * field_size;
	vec3 col = crop(cell.b) * (0.93 + 0.14 * cell.a);
	// Drill rows and the soft shadow under each hedge line.
	float a = cell.a * 6.283;
	float row = sin(dot(world.xz, vec2(cos(a), sin(a))) * 2.0);
	col *= 1.0 + smoothstep(-0.3, 0.3, row) * 0.07 * (1.0 - smoothstep(60.0, 300.0, dist));
	col = mix(hedge, col, smoothstep(0.8, 3.0, edge));
	col *= 0.9 + 0.2 * smoothstep(0.4, 0.6, vnoise(world.xz * 0.02));
	col *= 1.0 + clamp(slope_light, -0.4, 0.4) * 0.28;
	// Brush dabs: short flat strokes of a lighter and a darker tone.
	float near = 1.0 - smoothstep(25.0, 90.0, dist);
	float strokes = (step(0.68, vnoise(world.xz * vec2(2.6, 5.0))) - step(0.7, vnoise(world.xz * vec2(5.5, 2.4) + 19.0))) * 0.22 * near;
	vec3 roadside = mix(verge, bank, COLOR.b) * (1.0 + strokes + (smoothstep(0.45, 0.55, vnoise(world.xz * 0.5)) - 0.5) * 0.3);
	col = mix(col, litter * (1.0 + strokes * 1.5), COLOR.r);
	col = mix(col, roadside, COLOR.g);
	col *= mix(vec3(1.0), shade_tint, max(COLOR.a, COLOR.r));
	if (COLOR.a > 0.02 && dist < 70.0) {
		col = mix(col, col * sun_tint, coins(world.xz * 1.5, TIME) * COLOR.a * near * (1.0 - COLOR.b) * 0.6);
	}
	ALBEDO = col;
}
