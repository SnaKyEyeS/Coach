shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// Tree lines at the edge of a flat land, on rings that follow the eye. UV.x is
// the angle round the ring, UV.y 0 at the foot and 1 at the highest crest.

#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 colour : source_color;
uniform vec3 colour_dark : source_color;
uniform vec3 mist : source_color;
uniform float seed = 0.0;
uniform float fill = 0.55;

void vertex() {
	VERTEX.xz += CAMERA_POSITION_WORLD.xz;
}

void fragment() {
	float x = UV.x * 1100.0 + seed * 31.0;
	float clumps = vnoise(vec2(x * 0.11, seed)) * 0.65 + vnoise(vec2(x * 0.43, seed + 3.0)) * 0.25 + vnoise(vec2(x * 1.7, UV.y * 9.0)) * 0.16;
	float crest = smoothstep(1.0 - fill - 0.2, 1.0, clumps) * 0.95 + 0.05 + (vnoise(vec2(x * 4.0, UV.y * 30.0)) - 0.5) * 0.12;
	if (UV.y > crest) {
		discard;
	}
	float stroke = vnoise(vec2(x * 1.3, UV.y * 14.0));
	vec3 c = mix(colour, colour_dark, smoothstep(0.45, 0.65, stroke) * 0.7);
	ALBEDO = mix(c, mist, smoothstep(0.35, 0.0, UV.y) * 0.5);
}
