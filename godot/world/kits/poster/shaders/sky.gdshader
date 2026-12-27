shader_type sky;
// A poster sky: a banded gradient, a disc of sun in two rings, flat cloud bars.

uniform vec3 top : source_color;
uniform vec3 middle : source_color;
uniform vec3 horizon : source_color;
uniform vec3 below : source_color;
uniform vec3 sun : source_color;
uniform vec3 cloud : source_color;
uniform vec3 to_sun = vec3(0.4, 0.35, -0.85);
uniform float sun_size = 0.045;
uniform float third_ring = 0.0;  // strength of a wider third ring
// (azimuth, elevation, half length, half height), radians; azimuth 0 = north.
uniform vec4 bars[16];
uniform int bar_count = 0;

void sky() {
	vec3 d = normalize(EYEDIR);
	float e = d.y;
	vec3 col = mix(horizon, middle, smoothstep(0.03, 0.30, e));
	col = mix(col, top, smoothstep(0.16, 0.5, e));
	col = mix(col, below, smoothstep(0.02, -0.08, e));
	float a = acos(clamp(dot(d, normalize(to_sun)), -1.0, 1.0));
	col = mix(col, sun, third_ring * step(a, sun_size * 3.1));
	col = mix(col, sun, 0.10 * step(a, sun_size * 2.2));
	col = mix(col, sun, 0.16 * step(a, sun_size * 1.5));
	float az = atan(d.x, -d.z);
	float el = asin(clamp(e, -1.0, 1.0));
	for (int i = 0; i < bar_count; i++) {
		vec4 b = bars[i];
		float da = mod(az - b.x + PI, TAU) - PI;
		vec2 q = vec2(max(abs(da) * cos(b.y) - b.z + b.w, 0.0), el - b.y);
		float sd = length(q) - b.w;
		col = mix(col, cloud, (1.0 - smoothstep(-0.0012, 0.0012, sd)) * 0.92);
	}
	col = mix(col, sun, 1.0 - smoothstep(sun_size - 0.0012, sun_size + 0.0012, a));
	COLOR = col;
}
