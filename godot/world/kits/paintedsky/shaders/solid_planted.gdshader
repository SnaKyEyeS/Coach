shader_type spatial;
render_mode unshaded, cull_disabled;
// The same as solid.gdshader for planted things, which fade by distance.
// Painted solids: walls, roofs, trunks, boats, cattle, the rider. Two tones by
// the side the sun is on, broken by strokes. Vertex colour multiplies.

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 albedo : source_color;
uniform vec3 shade : source_color = vec3(0.7, 0.72, 0.82);
uniform vec3 to_sun;
uniform float strokes = 0.12;
uniform vec3 stroke_scale = vec3(2.0, 0.6, 2.0);
uniform float shadows = 1.0;
uniform float courses = 0.0; // height of a brick or tile course, m
uniform vec3 patch_colour : source_color;
uniform float patches = 0.0; // share of a hide that is the other colour

varying vec3 world;
varying vec3 normal;
varying vec3 local;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	normal = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	local = VERTEX;
	VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
}

void fragment() {
	vec3 n = normalize(normal);
	if (dot(n, CAMERA_POSITION_WORLD - world) < 0.0) {
		n = -n;
	}
	vec3 q = local / stroke_scale;
	float brush = vnoise(vec2(q.x + q.z, q.y) * 3.0) - 0.5 + (vnoise(vec2(q.x - q.z, q.y * 2.0) * 9.0) - 0.5) * 0.6;
	float lit = smoothstep(-0.1, 0.35, dot(n, to_sun) + brush * 0.35);
	vec3 c = albedo * COLOR.rgb * mix(shade, vec3(1.06, 1.04, 0.98), lit);
	c *= 1.0 + brush * strokes * 2.0;
	if (patches > 0.0) {
		// Big soft-edged patches painted round a hide.
		float blot = vnoise(local.xy * 2.1 + local.z * 1.3) * 0.7 + vnoise(local.zy * 4.0 + 7.0) * 0.3;
		vec3 other = patch_colour * mix(shade, vec3(1.06, 1.04, 0.98), lit);
		c = mix(c, other, smoothstep(-0.03, 0.03, blot - (1.0 - patches)));
	}
	if (courses > 0.0) {
		// Across a wall the courses go up; on a pavement they run along z.
		bool flat_top = abs(n.y) > 0.9;
		float h = flat_top ? world.z : world.y;
		float along = flat_top ? world.x : world.x + world.z;
		float row = floor(h / courses);
		float fade = 1.0 - smoothstep(0.25, 0.6, fwidth(h) / courses);
		float brick = hash21(vec2(row, floor(along / (courses * 2.6) + row * 0.5)));
		float mortar = 1.0 - smoothstep(0.05, 0.2, fract(h / courses));
		c *= 1.0 + ((brick - 0.5) * 0.26 - mortar * 0.16) * fade;
	}
	ALBEDO = mix(c, weathered(c, cloud_shadow(world.xz, TIME)), shadows);
}
