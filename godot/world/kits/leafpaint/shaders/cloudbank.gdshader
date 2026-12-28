shader_type spatial;
render_mode unshaded, blend_mix, depth_draw_never, cull_disabled, fog_disabled, shadows_disabled;
// A cloud lying across a mountain's flank (heaped top, flat base), or with
// `plume` the snow blown off a summit. A quad in the world; UV.x along it.

#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 top : source_color;
uniform vec3 under : source_color;
uniform bool plume = false;

void fragment() {
	float x = UV.x;
	float y = 1.0 - UV.y;
	float drift = TIME * 0.006;
	float alpha;
	float light = 1.0;
	if (plume) {
		// Streams from its left end, rising and fraying.
		float centre = 0.25 + x * 0.45 + (vnoise(vec2(x * 5.0 - drift * 12.0, 1.0)) - 0.5) * 0.25;
		float thick = 0.05 + x * 0.26;
		float n = vnoise(vec2(x * 9.0 - drift * 25.0, y * 14.0));
		alpha = smoothstep(thick, thick * 0.5, abs(y - centre) + (n - 0.5) * 0.14) * (1.0 - smoothstep(0.55, 1.0, x)) * 0.85;
	} else {
		float ends = smoothstep(0.0, 0.2, x) * smoothstep(1.0, 0.75, x);
		float heap = ends * (0.2 + 0.55 * vnoise(vec2(x * 7.0 + drift, 3.0)) + 0.3 * vnoise(vec2(x * 19.0 + drift * 2.0, 8.0)));
		float base = 0.18 + (vnoise(vec2(x * 4.0, 2.0)) - 0.5) * 0.05;
		alpha = smoothstep(base - 0.015, base + 0.015, y) * (1.0 - smoothstep(base + heap - 0.02, base + heap + 0.02, y)) * step(0.02, ends);
		light = smoothstep(base + 0.11, base + 0.17, y + (vnoise(vec2(x * 14.0, y * 8.0)) - 0.5) * 0.12);
		alpha *= 0.95;
	}
	ALBEDO = mix(under, top, light);
	ALPHA = alpha;
}
