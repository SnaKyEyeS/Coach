shader_type spatial;
render_mode unshaded, cull_disabled;
// The crowns of the needle trees (kit.crown, kit.card). One tree has two or
// three levels drawn over overlapping distances; they change over lobe by lobe,
// each lobe shrinking or growing about its own centre, never the whole tree.
// UV and COLOR.b: offset of the vertex from its lobe's centre.
// COLOR: r lobe tone, g height in the crown, a sway.
// INSTANCE_CUSTOM: r tone of the tree, g warm or cool.

#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 c0 : source_color;
uniform vec3 c1 : source_color;
uniform vec3 c2 : source_color;
uniform vec3 c3 : source_color;
uniform vec3 c4 : source_color;
uniform vec3 c5 : source_color;
uniform vec3 to_sun;
uniform bool card = false;

varying float tone;
varying float warmth;

void vertex() {
	vec3 origin = MODEL_MATRIX[3].xyz;
	float d = distance(origin, CAMERA_POSITION_WORLD);
	// How far through the hand-over at each end of this level the tree is.
	float in_ = lod_range.y > 0.0 ? clamp((d - lod_range.x) / (lod_range.y - lod_range.x), 0.0, 1.0) : 1.0;
	float out_ = lod_range.w > 0.0 ? clamp((d - lod_range.z) / (lod_range.w - lod_range.z), 0.0, 1.0) : 0.0;
	if (card) {
		// Opens about the trunk, behind the lobes that are leaving.
		float k = smoothstep(0.0, 0.7, in_) * (1.0 - out_);
		VERTEX.xz *= k;
		VERTEX.y *= step(0.001, k);
	} else {
		vec3 offset = vec3(UV.x, (COLOR.b - 0.5) * 4.0, UV.y);
		// Each lobe changes at its own moment, so a tree turns over gradually.
		float own = fract(sin(dot(floor((VERTEX - offset) * 8.0), vec3(12.99, 78.23, 37.72))) * 43758.55);
		// Lobes of the further level are whole before those of the nearer go.
		float k = smoothstep(own * 0.35, own * 0.35 + 0.3, in_) * (1.0 - smoothstep(0.35 + own * 0.35, 0.65 + own * 0.35, out_));
		VERTEX -= offset * (1.0 - k);
		float phase = TIME * 1.1 + origin.x * 0.31 + origin.z * 0.23 + VERTEX.y * 0.7;
		VERTEX.x += sin(phase) * 0.05 * COLOR.a;
		VERTEX.y += sin(phase * 1.7) * 0.025 * COLOR.a;
	}
	vec3 n = normalize(MODEL_NORMAL_MATRIX * NORMAL);
	vec3 world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float ahead = max(dot(normalize(world - CAMERA_POSITION_WORLD), to_sun), 0.0);
	// The side of the crown that faces the sun is the light one.
	vec3 round = normalize((MODEL_MATRIX * vec4(VERTEX.x, 0.0, VERTEX.z, 0.0)).xyz + vec3(0.0, 0.001, 0.0));
	tone = INSTANCE_CUSTOM.r + (COLOR.r - 0.5) * 0.42 + (COLOR.g - 0.5) * 0.3
		+ dot(round, to_sun) * 0.14 + dot(n, to_sun) * 0.06 + ahead * ahead * 0.12;
	warmth = INSTANCE_CUSTOM.g;
}

void fragment() {
	float t = clamp(tone, 0.0, 1.0) * 5.0;
	int i = int(t);
	vec3 ramp[6] = vec3[6](c0, c1, c2, c3, c4, c5);
	ALBEDO = mix(ramp[i], ramp[min(i + 1, 5)], smoothstep(0.3, 0.7, fract(t)))
		* mix(vec3(0.92, 1.0, 1.08), vec3(1.1, 1.02, 0.86), warmth);
}
