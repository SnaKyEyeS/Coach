shader_type spatial;
render_mode unshaded, cull_disabled;
// A cold tarn: deep blue to a turquoise rim, holding the sky, its clouds and
// the skyline of the peaks upside down.

#include "../../core/shaders/noise.gdshaderinc"
#include "../../kits/paintedsky/shaders/weather.gdshaderinc"
#include "../../kits/paintedsky/shaders/skycolour.gdshaderinc"

uniform vec3 deep : source_color;
uniform vec3 shallow : source_color;
uniform vec3 rock : source_color;
uniform vec3 snow : source_color;
uniform vec3 glint : source_color;
// Tangent of the elevation of the peaks, by azimuth, seen from this water.
uniform float skyline[128];
uniform vec4 basin; // centre x, z, radius across, along
uniform float turn;

varying vec3 world;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec3 v = world - CAMERA_POSITION_WORLD;
	float dist = length(v);
	v /= dist;
	float ruffle = smoothstep(0.6, 0.8, vnoise((world.xz - WIND * TIME * 3.0) * vec2(0.022, 0.06)));
	vec2 rp = world.xz * vec2(1.1, 2.9) + vec2(TIME * 0.4, TIME * 0.6);
	vec2 wob = vec2(vnoise(rp) - 0.5, vnoise(rp * 1.3 + 9.0) - 0.5) * (0.004 + 0.035 * ruffle) / (1.0 + dist * 0.012);
	vec3 r = normalize(vec3(v.x + wob.x, max(-v.y + wob.y, 0.006), v.z + wob.y * 0.6));
	vec3 c = sky_colour(r, TIME);
	float at = fract(atan(r.x, -r.z) / TAU) * 128.0;
	int i = int(at) % 128;
	float top = mix(skyline[i], skyline[(i + 1) % 128], fract(at));
	float el = r.y / max(length(r.xz), 0.01);
	// Broken into level strokes by the breeze.
	float stroke = vnoise(vec2(world.x * 0.05 + world.z * 0.02, dist * 0.22 - TIME * 0.5));
	if (el + (stroke - 0.5) * 0.02 < top) {
		float high = el / top + (vnoise(vec2(at * 3.0, el * 60.0)) - 0.5) * 0.3;
		c = mix(rock * (0.85 + 0.3 * vnoise(vec2(at * 5.0, el * 14.0))), snow, smoothstep(0.55, 0.62, high));
	}
	// The mirror deepens where one looks down into it.
	c = mix(c * vec3(0.86, 0.93, 0.97), deep, smoothstep(0.04, 0.4, -v.y) * 0.8);
	c = mix(c, deep * 1.25, ruffle * 0.55);
	// Clear shallows round the shore.
	vec2 q = world.xz - basin.xy;
	q = vec2(q.x * cos(turn) + q.y * sin(turn), -q.x * sin(turn) + q.y * cos(turn)) / basin.zw;
	float rim = smoothstep(0.66, 1.02, length(q) + (vnoise(world.xz * 0.11) - 0.5) * 0.3);
	c = mix(c, shallow, rim * 0.8);
	float line = smoothstep(0.7, 0.78, vnoise(vec2(world.x * 0.35 - TIME * 0.3, world.z * 1.6))) * (1.0 - smoothstep(60.0, 320.0, dist));
	c = mix(c, glint, line * ruffle * 0.75);
	ALBEDO = mix(c, weathered(c, cloud_shadow(world.xz, TIME)), 0.4);
}
