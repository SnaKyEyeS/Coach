shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Falling water as stripes sliding down. UV = (-1..1 across, m along).
#include "res://kits/poster/shaders/poster.gdshaderinc"
#include "res://core/shaders/noise.gdshaderinc"

uniform vec3 water : source_color;
uniform vec3 foam : source_color;

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	// Tapered streaks of foam, each lane with its own pace.
	float x = (UV.x + 1.0) * 3.5 + 0.25 * sin(UV.y * 0.35);
	float lane = floor(x);
	float f = vnoise(vec2(lane * 7.3, (UV.y - TIME * (6.0 + mod(lane, 3.0))) * 0.16));
	float half = 0.06 + 0.46 * smoothstep(0.3, 0.75, f);
	vec3 col = abs(fract(x) - 0.5) < half ? foam : water;
	float edge = 0.8 + 0.2 * vnoise(vec2((UV.y - TIME * 7.0) * 0.6, sign(UV.x) * 3.0));
	if (abs(UV.x) > edge) {
		discard;
	}
	ALBEDO = haze(col, wp, CAMERA_POSITION_WORLD);
}
