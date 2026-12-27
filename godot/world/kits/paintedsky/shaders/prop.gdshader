shader_type spatial;
render_mode unshaded, cull_disabled;
// solid.gdshader for merged props: what was one material each is carried by
// the vertices (kits/paintedsky/batch.gd), so that everything built in one
// piece of the map is one draw call. CUSTOM0: colour (linear), strokes;
// CUSTOM1: stroke scale, course height; CUSTOM2: shade, share of patches;
// CUSTOM3: patch colour. UV and UV2.x: where the vertex was in its own model.

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"

uniform vec3 to_sun;

varying vec3 world;
varying vec3 normal;
varying vec3 local;
varying flat vec4 look;
varying flat vec4 grain;
varying flat vec4 shaded;
varying flat vec3 patch_colour;

void vertex() {
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	normal = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	local = vec3(UV, UV2.x);
	look = CUSTOM0;
	grain = CUSTOM1;
	shaded = CUSTOM2;
	patch_colour = CUSTOM3.rgb;
}

void fragment() {
	vec3 n = normalize(normal);
	if (dot(n, CAMERA_POSITION_WORLD - world) < 0.0) {
		n = -n;
	}
	vec3 q = local / grain.xyz;
	float brush = vnoise(vec2(q.x + q.z, q.y) * 3.0) - 0.5 + (vnoise(vec2(q.x - q.z, q.y * 2.0) * 9.0) - 0.5) * 0.6;
	float lit = smoothstep(-0.1, 0.35, dot(n, to_sun) + brush * 0.35);
	vec3 tone = mix(shaded.rgb, vec3(1.06, 1.04, 0.98), lit);
	vec3 c = look.rgb * COLOR.rgb * tone;
	c *= 1.0 + brush * look.a * 2.0;
	if (shaded.a > 0.0) {
		float blot = vnoise(local.xy * 2.1 + local.z * 1.3) * 0.7 + vnoise(local.zy * 4.0 + 7.0) * 0.3;
		c = mix(c, patch_colour * tone, smoothstep(-0.03, 0.03, blot - (1.0 - shaded.a)));
	}
	float courses = grain.w;
	if (courses > 0.0) {
		bool flat_top = abs(n.y) > 0.9;
		float h = flat_top ? world.z : world.y;
		float along = flat_top ? world.x : world.x + world.z;
		float row = floor(h / courses);
		float fade = 1.0 - smoothstep(0.25, 0.6, fwidth(h) / courses);
		float brick = hash21(vec2(row, floor(along / (courses * 2.6) + row * 0.5)));
		float mortar = 1.0 - smoothstep(0.05, 0.2, fract(h / courses));
		c *= 1.0 + ((brick - 0.5) * 0.26 - mortar * 0.16) * fade;
	}
	ALBEDO = weathered(c, cloud_shadow(world.xz, TIME));
}
