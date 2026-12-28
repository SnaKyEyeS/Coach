shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The road on a long evening: a wandering centre line, and where COLOR.r says
// trees stand beside it, their shadows laid across in broad slanting bars.
// UV = (m across, m along).
#include "poster.gdshaderinc"
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 surface : source_color;
uniform vec3 surface_2 : source_color;
uniform vec3 dust : source_color;
uniform vec3 line : source_color;
uniform vec3 shadow_tint : source_color = vec3(0.68, 0.62, 0.76);
uniform float spacing = 14.0;  // the trees' own, so that each bar has its tree

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

float stripe(float d, float half_width) {
	return 1.0 - smoothstep(half_width - fwidth(d), half_width + fwidth(d), abs(d));
}

void fragment() {
	float x = UV.x;
	float s = UV.y;
	vec3 col = vnoise(vec2(x * 0.45, s * 0.06)) > 0.55 ? surface_2 : surface;
	float ragged = vnoise(vec2(s * 0.7, sign(x) * 4.0)) * 0.22;
	col = mix(col, dust, step(1.45 - ragged, abs(x)));
	float wander = 0.07 * sin(s * 0.9) + 0.09 * sin(s * 0.23);
	col = mix(col, line * 0.92, stripe(x - wander, 0.05) * step(fract(s / 4.0), 0.72));
	col = mix(col, line, stripe(abs(x) - 1.34, 0.035));
	float phase = (s + x * 1.5) / spacing;
	float bar = step(fract(phase), 0.34);
	col = mix(col, col * shadow_tint, bar * step(0.5, COLOR.r) * (1.0 - smoothstep(0.3, 0.6, fwidth(phase))));
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
