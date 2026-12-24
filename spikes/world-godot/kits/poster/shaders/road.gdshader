shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A flat road with a painted line. UV = (m across, m along). COLOR.r codes a
// thrown shadow: 0.5 + side * amount / 2.
#include "res://kits/poster/shaders/poster.gdshaderinc"
#include "res://core/shaders/noise.gdshaderinc"

uniform vec3 surface : source_color;
uniform vec3 surface_2 : source_color;
uniform vec3 dust : source_color;
uniform vec3 line : source_color;
uniform vec3 shadow_tint : source_color = vec3(0.68, 0.64, 0.76);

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
	col = mix(col, dust, step(1.42 - ragged, abs(x)));
	float dash = step(fract(s / 5.0), 0.62);
	col = mix(col, line, stripe(x - 0.05 * sin(s * 0.21), 0.055) * dash);
	col = mix(col, line * 0.85, stripe(abs(x) - 1.3, 0.03));
	float code = COLOR.r * 2.0 - 1.0;
	float amount = abs(code);
	if (amount > 0.12) {
		float across = x * sign(code);
		float edge = 1.8 - amount * 3.8 + 0.5 * abs(fract(s / 7.0) - 0.5) + x * 0.25;
		if (across > edge) {
			col *= shadow_tint;
		}
	}
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
