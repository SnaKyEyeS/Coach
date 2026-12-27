// The painted sky in a given direction, for the sky itself and for water that
// mirrors it. The clouds are two panoramas painted once (cloudbake.gdshader)
// that turn slowly round the eye. Include after noise.

uniform sampler2D clouds_near : source_color, repeat_enable, filter_linear;
uniform sampler2D clouds_far : source_color, repeat_enable, filter_linear;
uniform vec4 spans; // near low, near high, far low, far high (radians)
uniform vec3 sky_top : source_color;
uniform vec3 sky_middle : source_color;
uniform vec3 sky_low : source_color;
uniform vec3 sky_horizon : source_color;
uniform float cover = 0.0; // 0 fair to 1: more and greyer cloud
uniform vec3 cloud_tint : source_color = vec3(1.0);

vec4 cloud_layer(sampler2D tex, vec2 span, vec3 d, float az, float el, float turn, float time) {
	float v = 1.0 - (el - span.x) / (span.y - span.x);
	if (v < 0.0 || v > 1.0) {
		return vec4(0.0);
	}
	// The panorama starts due south.
	vec2 uv = vec2(fract(az / TAU + 0.5 + turn), v);
	// A slow churn, so that the clouds are not rigid cut-outs.
	// Noise over the direction itself: no seam anywhere round the compass.
	vec2 at = vec2(d.x * 15.0 + d.z * 4.0, d.z * 15.0 - d.x * 4.0);
	vec2 churn = vec2(vnoise(at + vec2(el * 9.0, time * 0.035)), vnoise(at.yx + vec2(9.0 - time * 0.03, el * 9.0))) - 0.5;
	uv += churn * vec2(0.0022, 0.009);
	// No seam in the derivatives where the panorama closes.
	return textureLod(tex, uv, 0.0);
}

vec3 sky_colour(vec3 d, float time) {
	float el = asin(clamp(d.y, -1.0, 1.0));
	float az = atan(d.x, -d.z);
	float deg = degrees(max(el, 0.0));
	vec3 col = mix(sky_horizon, sky_low, smoothstep(0.0, 6.0, deg));
	col = mix(col, sky_middle, smoothstep(5.0, 18.0, deg));
	col = mix(col, sky_top, smoothstep(16.0, 40.0, deg));
	// Broad strokes in the blue.
	float wash = vnoise(vec2(az * 9.0 + el * 6.0, el * 46.0)) - 0.5;
	col *= 1.0 + wash * 0.035 + (vnoise(vec2(az * 30.0, el * 120.0)) - 0.5) * 0.025;
	// Under a coming bank the blue itself pales and greys.
	col = mix(col, vec3(dot(col, vec3(0.25, 0.55, 0.2))) * vec3(1.02, 1.05, 1.1), cover * 0.4);
	// turn = whole turns: one in 40 minutes for the near clouds.
	vec4 far = cloud_layer(clouds_far, spans.zw, d, az, el, -time * 0.00012, time);
	col = mix(col, mix(far.rgb * cloud_tint, sky_horizon, 0.3 * (1.0 - smoothstep(0.0, 9.0, deg))), far.a);
	vec4 near = cloud_layer(clouds_near, spans.xy, d, az, el, -time * 0.00042, time);
	// Over minutes whole masses thin away and others fill out.
	vec2 age = vec2(d.x * 3.1 + el * 2.0, d.z * 3.1 - el * 2.0);
	float thin = smoothstep(0.52, 0.8, vnoise(age + vec2(time * 0.016, -time * 0.011)) * 0.75
			+ vnoise(age * 3.7 - time * 0.02) * 0.25);
	near.a = clamp((near.a - thin * 0.95) / max(1.0 - thin * 0.95, 0.05), 0.0, 1.0);
	if (cover > 0.01) {
		// A second bank of the same clouds fills the gaps.
		vec4 more = cloud_layer(clouds_near, spans.xy * 1.3, d, az, el, 0.37 - time * 0.0003, time);
		near = vec4(mix(more.rgb, near.rgb, near.a), max(near.a, more.a * cover));
	}
	col = mix(col, mix(near.rgb * cloud_tint, sky_horizon, 0.45 * (1.0 - smoothstep(0.0, 8.0, deg))), near.a);
	return col;
}
