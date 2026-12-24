shader_type spatial;
render_mode unshaded, cull_disabled;
// A cold tarn: the sky, its clouds and the skyline of the peaks, upside down.

#include "../../core/shaders/noise.gdshaderinc"
#include "../../kits/paintedsky/shaders/weather.gdshaderinc"
#include "../../kits/paintedsky/shaders/skycolour.gdshaderinc"

uniform vec3 deep : source_color;
uniform vec3 rock : source_color;
uniform vec3 snow : source_color;
uniform vec3 glint : source_color;
// Tangent of the elevation of the peaks, by azimuth, seen from the basin.
uniform float skyline[128];

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec3 v = world - CAMERA_POSITION_WORLD;
	float dist = length(v);
	v /= dist;
	float ruffle = smoothstep(0.5, 0.72, vnoise((world.xz - WIND * TIME * 3.0) * vec2(0.03, 0.075)));
	vec2 rp = world.xz * vec2(1.1, 2.9) + vec2(TIME * 0.4, TIME * 0.6);
	vec2 wob = vec2(vnoise(rp) - 0.5, vnoise(rp * 1.3 + 9.0) - 0.5) * (0.006 + 0.05 * ruffle) / (1.0 + dist * 0.012);
	vec3 r = normalize(vec3(v.x + wob.x, max(-v.y + wob.y, 0.006), v.z + wob.y * 0.6));
	vec3 c = sky_colour(r, TIME);
	float at = fract(atan(r.x, -r.z) / TAU) * 128.0;
	int i = int(at) % 128;
	float top = mix(skyline[i], skyline[(i + 1) % 128], fract(at));
	float el = r.y / max(length(r.xz), 0.01);
	// Broken into level strokes by the breeze.
	float stroke = vnoise(vec2(world.x * 0.05 + world.z * 0.02, dist * 0.22 - TIME * 0.5));
	if (el + (stroke - 0.5) * 0.05 < top) {
		vec3 m = mix(rock, snow, smoothstep(0.62, 0.68, el / top + (vnoise(vec2(at * 3.0, el * 60.0)) - 0.5) * 0.25));
		c = mix(c, m, 0.82 - 0.45 * smoothstep(0.55, 0.75, stroke));
	}
	c = mix(c, deep, 0.22 + 0.45 * smoothstep(0.08, 0.5, -v.y));
	c = mix(c, c * 0.8 + deep * 0.25, ruffle);
	float line = smoothstep(0.68, 0.76, vnoise(vec2(world.x * 0.35 - TIME * 0.3, world.z * 1.6))) * (1.0 - smoothstep(60.0, 320.0, dist));
	c = mix(c, glint, line * ruffle * 0.75);
	ALBEDO = mix(c, weathered(c, cloud_shadow(world.xz, TIME)), 0.45);
}
