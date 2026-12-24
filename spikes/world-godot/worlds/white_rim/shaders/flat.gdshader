shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Vertex colour in the painted light, for things that are not layered rock.
// albedo tints meshes without vertex colours (the rider).
#include "canyon.gdshaderinc"

uniform vec3 albedo : source_color = vec3(1.0);
uniform float air = 1.0;

varying vec3 wp;
varying vec3 wn;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = mat3(MODEL_MATRIX) * NORMAL;
}

void fragment() {
	vec3 n = normalize(wn) * (FRONT_FACING ? 1.0 : -1.0);
	vec3 col = canyon_light(lin(COLOR.rgb) * albedo, n, wp);
	ALBEDO = mix(col, canyon_air(col, wp, CAMERA_POSITION_WORLD), air);
}
