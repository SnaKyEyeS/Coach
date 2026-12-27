shader_type spatial;
render_mode unshaded, cull_disabled;
// Still water that holds the sky and its moving clouds. UV = (m from one bank,
// m along), UV2.x = width in metres.

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"
#include "skycolour.gdshaderinc"

uniform vec3 deep : source_color;
uniform vec3 reflection : source_color;
uniform vec3 glint : source_color;
uniform float weed = 0.0;

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec3 v = world - CAMERA_POSITION_WORLD;
	float dist = length(v);
	v /= dist;
	// Ripples in patches: smooth water between wind-ruffled water.
	float ruffle = smoothstep(0.45, 0.7, vnoise((world.xz - WIND * TIME * 2.0) * vec2(0.045, 0.11)));
	vec2 rp = world.xz * vec2(1.9, 4.6) + vec2(TIME * 0.35, TIME * 0.5);
	vec2 wob = vec2(vnoise(rp) - 0.5, vnoise(rp * 1.3 + 9.0) - 0.5) * (0.008 + 0.035 * ruffle) / (1.0 + dist * 0.03);
	vec3 r = vec3(v.x + wob.x, max(-v.y + wob.y, 0.008), v.z + wob.y * 0.5);
	vec3 c = sky_colour(normalize(r), TIME);
	c = mix(c, deep, 0.16 + 0.5 * smoothstep(0.12, 0.6, -v.y));
	c = mix(c, c * 0.86 + deep * 0.1, ruffle * 0.7);
	// Water never gives the sky back whole.
	c = mix(c, sky_low * 0.8 + deep * 0.2, 0.3);
	// The far bank and its row of trees, upside down: where the mirrored ray
	// meets that bank, is it below the silhouette there?
	vec2 across = vec2(cos(UV2.y), sin(UV2.y));
	vec2 along = vec2(across.y, -across.x);
	vec2 flat_v = v.xz / max(length(v.xz), 0.01);
	float rate = dot(flat_v, across);
	float reach = (rate > 0.0 ? UV2.x - UV.x : UV.x) / max(abs(rate), 0.03);
	float hit = UV.y + reach * dot(flat_v, along) + wob.x * 60.0;
	float rise = reach * (-v.y) / max(length(v.xz), 0.01) + (wob.y) * 14.0;
	float cell = hit / 9.0;
	float stem = (fract(cell) - 0.5) * 9.0;
	float tall = step(0.3, hash21(vec2(floor(cell), 4.0)));
	float crowns = tall * sqrt(max(1.0 - stem * stem / 5.0, 0.0)) * (2.2 + 1.8 * hash21(vec2(floor(cell), 8.0)));
	float skyline = 0.8 + 0.4 * vnoise(vec2(hit * 0.9, 2.0)) + crowns * (0.8 + 0.4 * vnoise(vec2(hit * 2.3, rise * 3.0)));
	float mirrored = (1.0 - smoothstep(skyline - 0.25, skyline + 0.25, rise)) * (1.0 - weed);
	c = mix(c, reflection * 0.9 + deep * 0.15, mirrored * 0.82);
	// The banks stand upside down in the water, their edges broken into strokes.
	float edge = min(UV.x, UV2.x - UV.x);
	// Uneven clumps, not a comb: slow swells of growth with ragged tips.
	float shake = (vnoise(vec2(UV.y * 0.9 + vnoise(vec2(UV.y * 0.31, 5.0)) * 3.0, UV.x * 1.3 - TIME * 0.3)) - 0.5) * 1.1
			+ (vnoise(vec2(UV.y * 0.13, 3.0)) - 0.5) * 2.6;
	float bank = 1.0 - smoothstep(0.4, 2.3, edge + shake);
	c = mix(c, reflection * (0.9 + 0.3 * step(0.55, vnoise(vec2(UV.y * 0.6, UV.x * 4.0)))), bank * 0.85);
	// A few long broken bands of sky lying along the water.
	float run = vnoise(vec2(UV.y * 0.07 - TIME * 0.12, UV.x * 1.9)) * 0.75 + vnoise(vec2(UV.y * 0.35 - TIME * 0.3, UV.x * 4.7)) * 0.25;
	float line = smoothstep(0.64, 0.7, run) * (1.0 - smoothstep(30.0, 140.0, dist));
	c = mix(c, glint, line * (0.25 + 0.5 * ruffle) * (1.0 - bank));
	c = mix(c, deep * 1.25, weed * (0.45 + 0.4 * smoothstep(0.45, 0.6, vnoise(world.xz * vec2(1.3, 0.35)))));
	ALBEDO = mix(c, weathered(c, cloud_shadow(world.xz, TIME)), 0.55);
}
