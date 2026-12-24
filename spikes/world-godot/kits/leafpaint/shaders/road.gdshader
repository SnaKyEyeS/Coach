shader_type spatial;
render_mode unshaded;
// UV = (metres across from the centre, metres along). COLOR.r = canopy above.

#include "res://core/shaders/noise.gdshaderinc"
#include "coins.gdshaderinc"

uniform int surface = 0;  // 0 old tarmac, 1 packed earth, 2 cobbles
uniform vec3 albedo : source_color;
uniform vec3 albedo_2 : source_color;
uniform vec3 grass : source_color;
uniform vec3 grass_2 : source_color;
uniform vec3 shade_tint : source_color;
uniform vec3 sun_tint : source_color;
uniform float open_coins = 0.35;  // strength of the dapple with no canopy
uniform float canopy_coins = 1.0;  // and under a full one
uniform float sunlit = 0.0;  // warmth of the lane wherever no shadow falls

uniform sampler2D shade_map : hint_default_black, filter_linear;
uniform vec4 shade_area = vec4(0.0, 0.0, 1.0, 1.0);

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float x = UV.x;
	float s = UV.y;
	float fine = 1.0 - smoothstep(0.03, 0.12, fwidth(s));
	float wheel = 1.0 - smoothstep(0.24, 0.4, abs(abs(x) - 0.7) + (vnoise(vec2(s * 0.7, x * 2.0)) - 0.5) * 0.4);
	float ragged = vnoise(vec2(s * 1.9, x * 3.0)) * 0.35 + vnoise(vec2(s * 0.3, x)) * 0.3;
	vec3 col;
	if (surface == 2) {
		float row = floor(s / 0.2);
		float u = x / 0.3 + hash21(vec2(row, 3.0)) + vnoise(vec2(x * 2.0, row)) * 0.35;
		vec2 id = vec2(floor(u), row);
		vec2 f = vec2(fract(u), fract(s / 0.2)) * 2.0 - 1.0;
		float r = pow(pow(abs(f.x), 4.0) + pow(abs(f.y), 4.0), 0.25);
		float stone = 1.0 - smoothstep(0.8, 0.95, r);
		col = mix(albedo, albedo_2, step(0.6, hash21(id))) * (0.9 + 0.18 * hash21(id + 7.0));
		col *= 1.0 + smoothstep(0.15, 0.55, f.y) * 0.2 * fine;
		vec3 joint = mix(albedo_2 * 0.5, grass, step(0.55, vnoise(vec2(x * 1.6, s * 0.4))) * (1.0 - wheel));
		col = mix(joint, col, mix(0.82, stone, fine));
	} else {
		col = mix(albedo, albedo_2, wheel * (surface == 0 ? 0.5 : 1.0));
		// Flat flecks of stone and dry leaves.
		col *= 1.0 + (step(0.7, vnoise(vec2(x, s) * 8.0)) - step(0.72, vnoise(vec2(x, s) * 6.0 + 31.0))) * 0.14 * fine;
		float crown = 1.0 - smoothstep(0.18, 0.3, abs(x) + (ragged - 0.3) * 0.55);
		float tuft = smoothstep(0.34, 0.42, vnoise(vec2(x * 5.0, s * 1.6)));
		col = mix(col, mix(grass, grass_2, step(0.55, vnoise(vec2(x, s) * 12.0))), crown * tuft * (surface == 0 ? 0.7 : 1.0));
	}
	float creep = smoothstep(1.0, 1.4, abs(x) + ragged * 0.75 - 0.22);
	col = mix(col, mix(grass, grass_2, step(0.5, vnoise(vec2(x, s) * 7.0))), creep);
	float canopy = COLOR.r;
	col *= mix(vec3(1.0), shade_tint, canopy);
	float cast = texture(shade_map, (world.xz - shade_area.xy) * shade_area.zw).r;
	col *= mix(vec3(1.0), shade_tint * vec3(0.95, 0.98, 1.06), cast);
	col = mix(col, col * sun_tint, coins(vec2(x, s), TIME) * mix(open_coins, canopy_coins, canopy) * (1.0 - cast));
	col = mix(col, col * sun_tint, sunlit * (1.0 - smoothstep(0.0, 0.5, cast)));
	ALBEDO = col;
}
