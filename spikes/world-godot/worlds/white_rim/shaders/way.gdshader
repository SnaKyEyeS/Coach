shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The pale line of a road seen from far off. UV.y 1: the foot of the band,
// which hangs further below the road the further the eye is, so that the line
// keeps a width on screen and nothing appears at once.

varying vec3 wp;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float d = distance(wp, CAMERA_POSITION_WORLD);
	float grow = smoothstep(140.0, 450.0, d);
	// Nothing near at hand: the two edges lie on one another.
	VERTEX.y += -0.3 - UV.y * grow * clamp(d * 0.014, 0.0, 12.0);
}

void fragment() {
	vec3 col = pow(vec3(0.95, 0.72, 0.52), vec3(2.2));
	float a = clamp((distance(wp, CAMERA_POSITION_WORLD) - 250.0) / 7000.0, 0.0, 1.0);
	ALBEDO = mix(col, pow(vec3(0.68, 0.66, 0.74), vec3(2.2)), pow(a, 0.7) * 0.7);
}
