shader_type sky;
// First light: deep blue overhead, a gold glow where the sun is about to clear
// the peaks, fading stars, a few drawn lines of cloud.
#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 top : source_color;
uniform vec3 middle : source_color;
uniform vec3 horizon : source_color;
uniform vec3 below : source_color;
uniform vec3 glow : source_color;
uniform vec3 cloud : source_color;
// The pink band that stands opposite a low sun (alpha = strength).
uniform vec4 belt : source_color = vec4(0.0);
uniform vec3 to_sun = vec3(0.2, 0.1, -0.97);
uniform vec4 lines[10];  // azimuth, elevation, half length, wave phase (radians)

void sky() {
	vec3 d = EYEDIR;
	float e = d.y;
	float az = atan(d.x, -d.z);
	vec3 col = mix(horizon, middle, smoothstep(0.0, 0.16, e));
	col = mix(col, top, smoothstep(0.12, 0.48, e));
	col = mix(col, below, smoothstep(0.0, -0.06, e));
	float near = max(dot(d, normalize(to_sun)), 0.0);
	col = mix(col, glow, clamp(pow(near, 14.0) * 0.85 + pow(near, 90.0) * 0.4, 0.0, 0.95));

	float opposite = smoothstep(0.35, -0.55, dot(normalize(d.xz + vec2(1e-5)), normalize(to_sun.xz)));
	col = mix(col, belt.rgb, belt.a * opposite * smoothstep(-0.02, 0.05, e) * (1.0 - smoothstep(0.08, 0.3, e)));

	// Stars on a grid of their own, a few per cell, going out towards the glow.
	vec2 g = vec2(az * 38.0, e * 38.0);
	vec2 id = floor(g);
	float keep = step(0.86, hash21(id));
	vec2 p = fract(g) - 0.2 - 0.6 * vec2(hash21(id + 5.0), hash21(id + 9.0));
	float size = 0.035 + 0.05 * hash21(id + 2.0);
	float star = keep * (1.0 - smoothstep(size * 0.6, size, length(p)));
	col = mix(col, cloud, star * smoothstep(0.1, 0.3, e) * (1.0 - pow(near, 4.0)) * 0.8);

	for (int i = 0; i < 10; i++) {
		vec4 l = lines[i];
		float da = atan(sin(az - l.x), cos(az - l.x));
		float taper = 1.0 - smoothstep(l.z * 0.6, l.z, abs(da));
		float y = l.y + 0.0045 * sin(da * 34.0 + l.w);
		float on = (1.0 - smoothstep(0.0011, 0.0022, abs(e - y))) * taper;
		col = mix(col, cloud, on * 0.5);
	}
	COLOR = col;
}
