// Weather of the painted-sky worlds: one wind for grass, water and the cloud
// shadows that cross the land. Include after core/shaders/noise.gdshaderinc.

const vec2 WIND = vec2(0.94, 0.34);

// The hour: worlds with keyed skies set these on their materials.
uniform vec3 light_tint : source_color = vec3(1.0);
uniform float overcast = 0.0;

// 0 in the sun, 1 under a cloud. Large soft patches drifting with the wind.
float cloud_shadow(vec2 xz, float time) {
	vec2 q = (xz - WIND * time * 11.0) / 120.0;
	float n = vnoise(q) * 0.68 + vnoise(q * 2.6 + 11.0) * 0.24 + vnoise(q * 9.0) * 0.08;
	return smoothstep(0.49 - overcast * 0.14, 0.54 - overcast * 0.14, n);
}

// Painted light: warm in the sun, cool and darker under a cloud.
vec3 weathered(vec3 c, float shadow) {
	vec3 sun = mix(vec3(1.13, 1.08, 0.95), vec3(0.9, 0.93, 0.98), overcast);
	return c * mix(sun, vec3(0.47, 0.58, 0.78), shadow * (1.0 - overcast * 0.3)) * light_tint;
}

// Sideways push of something that bends in the wind, per unit of bend.
vec2 gust(vec2 xz, float time) {
	float wave = sin(dot(xz, WIND) * 0.35 - time * 2.1) * 0.6 + sin(dot(xz, WIND.yx) * 0.9 - time * 3.3) * 0.25;
	return WIND * (0.45 + wave);
}
