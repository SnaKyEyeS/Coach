shader_type spatial;
render_mode unshaded, cull_disabled;
// Painted vegetation. No lights: the tone is composed here and looked up in a
// ramp of flat greens, so the screen shows exactly the chosen colours.
// COLOR: r leaf tone, g height in the mass, a sway.
// INSTANCE_CUSTOM: r tone of the mass, g warm or cool, b canopy overhead.

#include "../../../core/shaders/noise.gdshaderinc"
#include "../../../core/shaders/plants.gdshaderinc"

uniform vec3 c0 : source_color;
uniform vec3 c1 : source_color;
uniform vec3 c2 : source_color;
uniform vec3 c3 : source_color;
uniform vec3 c4 : source_color;
uniform vec3 c5 : source_color;
uniform vec3 to_sun;
uniform float sway = 0.0;
uniform float leaf_weight = 0.34;
uniform float height_weight = 0.34;
uniform float sun_weight = 0.16;
uniform float dapple = 0.0;
// 1: near the eye a mass is painted as one value with a soft edge of leaves, so
// that nothing boils as the bike moves; also nothing large hangs into the lens.
uniform float calm = 0.0;
// Under a roof the far end of the lane fades towards the light in the gap.
uniform vec3 deep_haze : source_color = vec3(0.0);
uniform float deep_amount = 0.0;
varying float haze;
varying float framing;  // how much of a painted frame this mass may be
varying float tone;
varying float warmth;
varying float canopy;
varying vec3 world;

void vertex() {
	vec3 at = MODEL_MATRIX[3].xyz;
	// Levels of detail grow and shrink, and no single leaf looms at the eye.
	VERTEX *= plant_scale(at, CAMERA_POSITION_WORLD);
	float eye = distance(at, CAMERA_POSITION_WORLD);
	if (calm > 0.0) {
		VERTEX *= mix(1.0, smoothstep(1.8, 4.5, eye), calm);
	}
	float phase = TIME * 1.3 + at.x * 0.31 + at.z * 0.23 + VERTEX.x * 2.0 + VERTEX.y * 1.3;
	VERTEX.x += sin(phase) * sway * COLOR.a;
	VERTEX.y += sin(phase * 1.7) * sway * COLOR.a * 0.5;
	world = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	vec3 n = normalize(MODEL_NORMAL_MATRIX * NORMAL);
	float ahead = max(dot(normalize(world - CAMERA_POSITION_WORLD), to_sun), 0.0);
	tone = INSTANCE_CUSTOM.r + (COLOR.r - 0.5) * leaf_weight + (COLOR.g - 0.5) * height_weight
		+ dot(n, to_sun) * sun_weight + ahead * ahead * ahead * INSTANCE_CUSTOM.r * 0.3;
	if (calm > 0.0) {
		float near = (1.0 - smoothstep(8.0, 20.0, eye)) * calm;
		// One lifted value for the whole mass, the leaves a shade above the body.
		// The outermost leaves, the silhouette, stay a step lighter.
		float flat_tone = 0.15 + INSTANCE_CUSTOM.r * 0.82 + (COLOR.b > 0.5 ? 0.0 : 0.05 + 0.1 * smoothstep(0.8, 1.0, COLOR.a));
		if (calm < 1.0) {
			flat_tone = 0.18 + INSTANCE_CUSTOM.r * 0.5;  // ground plants: close to the verge
		}
		tone = mix(tone, flat_tone, near * 0.85);
		if (COLOR.b > 0.5) {
			tone = flat_tone;
		}
	}
	haze = smoothstep(16.0, 62.0, eye) * INSTANCE_CUSTOM.b * deep_amount;
	framing = (1.0 - smoothstep(14.0, 40.0, eye)) * INSTANCE_CUSTOM.b * deep_amount;
	warmth = INSTANCE_CUSTOM.g;
	canopy = INSTANCE_CUSTOM.b;
}

void fragment() {
	float t = tone;
	if (dapple > 0.0 && canopy > 0.01) {
		float spot = smoothstep(0.55, 0.68, vnoise(world.xz * 1.1 + world.y * 0.7 + vec2(sin(TIME * 0.5), 0.0) * 0.15));
		// Sun comes in pools, with calm shade between them.
		float pool = smoothstep(0.4, 0.6, vnoise(world.xz * 0.06));
		t += canopy * (spot * pool * dapple - 0.1 - (1.0 - pool) * 0.07);
	}
	t = clamp(t, 0.0, 1.0) * 5.0;
	// Mostly flat steps, softened so they do not crawl.
	int i = int(t);
	vec3 ramp[6] = vec3[6](c0, c1, c2, c3, c4, c5);
	ALBEDO = mix(ramp[i], ramp[min(i + 1, 5)], smoothstep(0.3, 0.7, fract(t)))
		* mix(vec3(0.9, 1.0, 1.1), vec3(1.1, 1.0, 0.88), warmth);
	ALBEDO = mix(ALBEDO, deep_haze, haze);
	// A painter's frame: the near walls deepen towards the picture's edges,
	// which keeps the eye in the lane. Fixed to the screen, so nothing crawls.
	float edge = smoothstep(0.24, 0.62, length((SCREEN_UV - vec2(0.5, 0.42)) * vec2(1.0, 0.75)));
	ALBEDO *= 1.0 - framing * edge * 0.34;
}
