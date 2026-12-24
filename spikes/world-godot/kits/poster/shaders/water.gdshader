shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A river as a flat ribbon: cream shore, turquoise water, slow pale streaks.
// UV = (-1..1 across, m along).
#include "res://kits/poster/shaders/poster.gdshaderinc"
#include "res://core/shaders/noise.gdshaderinc"

uniform vec3 water : source_color;
uniform vec3 deep : source_color;
uniform vec3 streak : source_color;
uniform vec3 shore : source_color;

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float a = abs(UV.x);
	vec3 col = vnoise(vec2(UV.x * 1.7, UV.y * 0.02)) > 0.52 ? deep : water;
	float f = vnoise(vec2(UV.x * 7.0, (UV.y - TIME * 2.0) * 0.07));
	col = mix(col, streak, step(0.78, f) * step(a, 0.6));
	col = mix(col, shore, step(0.72 + 0.1 * vnoise(vec2(UV.y * 0.03, sign(UV.x))), a));
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
