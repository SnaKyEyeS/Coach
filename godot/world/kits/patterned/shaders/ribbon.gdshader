shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The road drawn bolder where it is far: a gold ribbon that widens with the
// distance, so that the whole climb reads across the valley. Vertices lie on
// the centre line; NORMAL points to their side.
#include "patterned.gdshaderinc"

uniform vec3 colour : source_color;
uniform float drop = 0.0;  // metres down the picture, for the shadow strip
uniform float appear_from = 110.0;
// UV.x = -1 or 1 across. The ribbon is tipped up as well as widened: a flat
// strip seen from below would vanish edge on.

varying vec3 wp;
varying float show;

void vertex() {
	vec3 at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float d = distance(at, CAMERA_POSITION_WORLD);
	show = smoothstep(appear_from, appear_from * 1.8, d);
	float half_width = clamp(d * 0.0064, 1.6, 14.0);
	VERTEX += NORMAL * half_width * show;
	VERTEX.y += (0.8 + d * 0.0042 + UV.x * min(d * 0.0032, 6.5) - drop * d * 0.0085) * show;
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	if (show <= 0.01) {
		discard;
	}
	ALBEDO = haze(colour, wp, CAMERA_POSITION_WORLD);
}
