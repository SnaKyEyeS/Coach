shader_type sky;

#include "../../../core/shaders/noise.gdshaderinc"

uniform vec3 zenith : source_color;
uniform vec3 middle : source_color;
uniform vec3 horizon : source_color;
uniform vec3 glow : source_color;
uniform vec3 cloud : source_color;
uniform vec3 to_sun;
// Heaped clouds with flat bases and firm tops, in two rows, instead of the
// soft wash.
uniform bool cumulus = false;

void sky() {
	vec3 d = EYEDIR;
	float up = max(d.y, 0.0);
	vec3 col = mix(horizon, middle, smoothstep(0.02, 0.22, up));
	col = mix(col, zenith, smoothstep(0.18, 0.75, up));
	// A warm bloom low in the sky, strongest towards the sun.
	float towards = max(dot(normalize(d.xz), normalize(to_sun.xz)), 0.0);
	col = mix(col, glow, (0.35 + 0.65 * towards * towards) * exp(-up * 6.0));
	col = mix(col, glow, pow(max(dot(d, to_sun), 0.0), 12.0) * 0.8);
	if (cumulus && d.y > 0.0) {
		float az = atan(d.x, -d.z);
		for (int k = 0; k < 3; k++) {
			// Each cloud sits a little higher or lower than its neighbour.
			float wide = k == 0 ? 4.0 : k == 1 ? 7.0 : 12.0;
			float base = (k == 0 ? 0.33 : k == 1 ? 0.2 : 0.12)
				+ (vnoise(vec2(az * wide * 0.35, float(k) * 11.0 + 3.0)) - 0.5) * (k == 0 ? 0.12 : 0.05);
			float u = az * wide + float(k) * 17.0 + TIME * 0.0015 * wide;
			// Where a cloud is, and the round heads heaped on it: two sets of
			// arches of different widths, each with its own height.
			float body = smoothstep(k == 2 ? 0.6 : 0.52, 0.72, vnoise(vec2(u * 0.9, float(k) * 5.0 + 1.3)));
			float big = sqrt(max(1.0 - pow(fract(u * 1.7) * 2.0 - 1.0, 2.0), 0.0)) * (0.3 + 0.7 * hash21(vec2(floor(u * 1.7), float(k))));
			float small = sqrt(max(1.0 - pow(fract(u * 4.3 + 0.4) * 2.0 - 1.0, 2.0), 0.0)) * (0.2 + 0.5 * hash21(vec2(floor(u * 4.3 + 0.4), 7.0)));
			float heap = sqrt(body) * (0.3 + 0.75 * max(big, small));
			// The angle wraps due south: the clouds sink away before the join.
			heap *= smoothstep(0.0, 0.35, PI - abs(az));
			float h = (d.y - base) / (k == 0 ? 0.11 : k == 1 ? 0.06 : 0.028);
			float inside = smoothstep(0.0, 0.04, h) * (1.0 - smoothstep(heap - 0.05, heap, h)) * step(0.02, body);
			vec3 tone = mix(mix(cloud, zenith, 0.25), cloud, smoothstep(0.16, 0.24, h + (vnoise(vec2(u * 6.0, h * 5.0)) - 0.5) * 0.2));
			col = mix(col, tone, inside * (k == 0 ? 0.95 : k == 1 ? 0.85 : 0.65));
		}
	} else if (d.y > 0.0) {
		vec2 uv = d.xz / (d.y + 0.22) * vec2(1.3, 2.1) + TIME * 0.002;
		float n = vnoise(uv) * 0.55 + vnoise(uv * 2.3 + 5.0) * 0.3 + vnoise(uv * 5.0) * 0.15;
		float body = smoothstep(0.58, 0.64, n) * smoothstep(0.04, 0.12, d.y) * (1.0 - smoothstep(0.3, 0.55, d.y));
		col = mix(col, cloud, body * 0.75);
	}
	COLOR = col;
}
