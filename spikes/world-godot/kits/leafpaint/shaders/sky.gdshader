shader_type sky;

#include "res://core/shaders/noise.gdshaderinc"

uniform vec3 zenith : source_color;
uniform vec3 middle : source_color;
uniform vec3 horizon : source_color;
uniform vec3 glow : source_color;
uniform vec3 cloud : source_color;
uniform vec3 to_sun;

void sky() {
	vec3 d = EYEDIR;
	float up = max(d.y, 0.0);
	vec3 col = mix(horizon, middle, smoothstep(0.02, 0.22, up));
	col = mix(col, zenith, smoothstep(0.18, 0.75, up));
	// A warm bloom low in the sky, strongest towards the sun.
	float towards = max(dot(normalize(d.xz), normalize(to_sun.xz)), 0.0);
	col = mix(col, glow, (0.35 + 0.65 * towards * towards) * exp(-up * 6.0));
	col = mix(col, glow, pow(max(dot(d, to_sun), 0.0), 12.0) * 0.8);
	if (d.y > 0.0) {
		vec2 uv = d.xz / (d.y + 0.22) * vec2(1.3, 2.1) + TIME * 0.002;
		float n = vnoise(uv) * 0.55 + vnoise(uv * 2.3 + 5.0) * 0.3 + vnoise(uv * 5.0) * 0.15;
		float body = smoothstep(0.58, 0.64, n) * smoothstep(0.04, 0.12, d.y) * (1.0 - smoothstep(0.3, 0.55, d.y));
		col = mix(col, cloud, body * 0.75);
	}
	COLOR = col;
}
