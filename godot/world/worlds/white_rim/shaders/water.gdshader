shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The Green River: silt-green water paling over its shallows, sand bars inside
// the bends, a slow current drawn in long lines, and on it the sky or, where
// the mirrored ray meets them, the canyon's walls. UV and COLOR: gorge.gd.
#include "canyon.gdshaderinc"

uniform vec3 reflected : source_color = vec3(0.55, 0.70, 0.82);
uniform float glow = 1.0;  // the water's own strength at this hour

const float HALF_WIDTH = 50.0;
const float SPEED = 0.9;  // m/s

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	vec3 to_eye = CAMERA_POSITION_WORLD - wp;
	float dist = length(to_eye);
	to_eye /= dist;
	float grazing = 1.0 - clamp(to_eye.y * 3.0, 0.0, 1.0);
	float s = UV.x;
	float o = UV.y;
	float drift = s - TIME * SPEED;
	float near = 1.0 - smoothstep(250.0, 900.0, dist);

	// How far out towards a bank, its edge uneven: 0 midstream, 1 at the sand.
	float edge = (vnoise(vec2(s / 26.0, sign(o) * 7.0)) - 0.5) * 16.0 + (vnoise(vec2(s / 7.0, o / 9.0)) - 0.5) * 6.0;
	float out_ = abs(o) + edge;
	// Inside a bend the river lays down what it carries.
	float bend = (COLOR.r - 0.5) * 2.0;
	float inside = max(bend * sign(o), 0.0);
	float bar = inside * 26.0 * (0.5 + vnoise(vec2(s / 90.0, 3.0)));
	// A bar in the stream here and there, long and thin, shoaling about it.
	float mid = (vnoise(vec2(s / 140.0, 9.0)) - 0.5) * 50.0;
	float shoal = smoothstep(0.66, 0.84, vnoise(vec2(s / 110.0, 1.0)))
			* (1.0 - smoothstep(3.0, 15.0, abs(o - mid + (vnoise(vec2(s / 17.0, o / 5.0)) - 0.5) * 8.0)));
	float shallow = max(smoothstep(HALF_WIDTH - 26.0 - bar, HALF_WIDTH + 1.0 - bar, out_), shoal);

	// The colour of the water itself, in steps as the rest is painted.
	vec3 col = vec3(0.30, 0.47, 0.42);
	float channel = (vnoise(vec2(s / 190.0, 4.0)) - 0.5) * 50.0;
	col = mix(col, vec3(0.23, 0.40, 0.40), step(abs(o - channel + (vnoise(vec2(s / 23.0, o / 11.0)) - 0.5) * 14.0), 11.0));
	col = mix(col, vec3(0.47, 0.51, 0.39), step(0.28, shallow));
	col = mix(col, vec3(0.60, 0.56, 0.40), step(0.62, shallow));
	float sand = step(0.93, shallow);

	// What lies on it. The mirrored ray runs on until a wall stands in it: the
	// canyon's steps, by their height at three distances from the bank.
	vec2 left = COLOR.gb * 2.0 - 1.0;
	vec2 away = -normalize(to_eye.xz);
	float across = dot(away, left);
	float ripple = vnoise(vec2(drift / 9.0, o / 1.4)) - 0.5 + (vnoise(vec2(drift / 3.0, o / 0.6 + 3.0)) - 0.5) * 0.5;
	float rise = max(to_eye.y + ripple * 0.05 * (0.3 + grazing), 0.004) / max(length(to_eye.xz), 0.01);
	float to_bank = max(HALF_WIDTH - o * sign(across), 0.0);
	float per = 1.0 / max(abs(across), 0.08);
	float skyline = 0.7 + 0.6 * vnoise(vec2((s + dot(away, vec2(-left.y, left.x)) * 150.0) / 75.0, sign(across) * 5.0));
	float low = (to_bank + 18.0) * per * rise;
	float hit = max(max(step(low, 22.0 * skyline), step((to_bank + 94.0) * per * rise, 72.0 * skyline)),
			step((to_bank + 306.0) * per * rise, 177.0 * skyline));
	// The wall as the water shows it: its own shade or light, darker than it.
	vec2 face = -left * sign(across);
	float lit = smoothstep(-0.1, 0.5, dot(vec3(face.x, 0.25, face.y), normalize(light_dir)));
	vec3 wall = mix(vec3(0.43, 0.25, 0.25), vec3(0.66, 0.37, 0.24) * light_tint, lit);
	wall *= 0.85 + 0.3 * vnoise(vec2(s / 11.0, low / 9.0));
	// Rock only tints the water, silty as it is; the sky lies on it.
	col = mix(col, mix(reflected, wall, hit), mix(0.2 + 0.4 * grazing, 0.27, hit) * (1.0 - sand));

	// The current: long lines of sky where the surface is stirred, and foam's
	// dull fleck on them, drifting down.
	float run = vnoise(vec2(drift / 21.0, o / 2.1 + vnoise(vec2(drift / 40.0, o / 17.0)) * 3.0));
	float patch_ = vnoise(vec2(drift / 120.0, o / 23.0));
	float streak = step(0.70, run) * step(0.42, patch_);
	col = mix(col, reflected * 1.3, streak * (0.34 + 0.24 * grazing) * (1.0 - sand));
	col *= 1.0 - 0.12 * step(run, 0.24) * step(patch_, 0.55) * near * (1.0 - sand);
	// From far off the broad sheen alone is left.
	col = mix(col, reflected * 1.15, 0.3 * step(0.66, vnoise(vec2(s / 90.0, o / 13.0))) * (1.0 - near));

	// Sand, wet at its edge.
	vec3 dry = mix(vec3(0.70, 0.55, 0.39), vec3(0.78, 0.62, 0.43), step(0.5, facet(vec2(s / 6.0, o / 3.0))));
	col = mix(col, mix(vec3(0.53, 0.43, 0.31), dry, step(0.97, shallow)), sand);
	col = lin(col) * glow;
	ALBEDO = mix(col, canyon_air(col, wp, CAMERA_POSITION_WORLD), 0.35);
}
