shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The Green River: its painted tones with the sky lying on them, more the
// flatter it is seen. The gorge's shadow darkens it little: water shows the
// sky when the rock round it no longer sees the sun.
#include "canyon.gdshaderinc"

uniform vec3 reflected : source_color = vec3(0.55, 0.70, 0.82);
uniform float glow = 1.0;  // the water's own strength at this hour

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec3 to_eye = normalize(CAMERA_POSITION_WORLD - wp);
	float grazing = 1.0 - clamp(to_eye.y * 3.0, 0.0, 1.0);
	vec3 col = mix(lin(COLOR.rgb), lin(reflected), 0.22 + 0.33 * grazing) * glow;
	ALBEDO = mix(col, canyon_air(col, wp, CAMERA_POSITION_WORLD), 0.35);
}
