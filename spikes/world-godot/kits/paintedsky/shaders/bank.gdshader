shader_type spatial;
render_mode unshaded, cull_disabled;
// Dykes, verges and canal banks. Vertex colour: r rough grass (0 gives way to
// farmland), g bare mud at the water's edge. UV = (m across, m along).

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"
#include "brush.gdshaderinc"
#include "fields.gdshaderinc"

uniform vec3 grass_dark : source_color;
uniform vec3 grass : source_color;
uniform vec3 grass_light : source_color;
uniform vec3 mud : source_color;

varying vec3 world;
varying vec2 slope_uv;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	slope_uv = UV;
}

void fragment() {
	float dist = length(world - CAMERA_POSITION_WORLD);
	vec2 p = world.xz;
	vec3 c = mix(grass_dark, grass, smoothstep(0.3, 0.7, vnoise(p * 0.45)));
	c = mix(c, grass_light, smoothstep(0.55, 0.75, vnoise(p * 0.13 + 4.0)) * 0.55);
	// Strokes laid down the slope of the dyke: long across the road.
	float s1 = ground_dabs(slope_uv, dist, vec2(0.5, 0.13), 0.65);
	float s2 = ground_dabs(slope_uv + 13.0, dist * 0.5, vec2(0.9, 0.3), 0.55);
	c = mix(c, s2 > 0.0 ? mix(c, grass_light, 0.6) : grass_dark, abs(s2) * 0.75);
	c = mix(c, s1 > 0.0 ? grass_light : grass_dark * 0.75, abs(s1) * 0.7);
	if (COLOR.r < 0.99) {
		c = mix(fields(p, dist), c, COLOR.r);
	}
	c = mix(c, mud * (1.0 + s1 * 0.2), COLOR.g);
	ALBEDO = weathered(c, cloud_shadow(p, TIME));
}
