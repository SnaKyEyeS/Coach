shader_type spatial;
render_mode unshaded, cull_disabled;
// The rock wall above the climb: columns and ledges, grass caught on the lower
// ones, meltwater falling, and the lip of the glacier hanging over the top.
// UV = (m along, share of the height); vertex colour r = 1 for ice.

#include "../../core/shaders/noise.gdshaderinc"
#include "../../kits/paintedsky/shaders/weather.gdshaderinc"
#include "../../kits/paintedsky/shaders/brush.gdshaderinc"

uniform vec3 rock_lit : source_color;
uniform vec3 rock_shade : source_color;
uniform vec3 ledge : source_color;
uniform vec3 ice : source_color;
uniform vec3 ice_shade : source_color;
uniform vec3 foam : source_color;
uniform vec3 to_sun;
uniform float falls[6]; // metres along, or far below zero

varying vec3 world;
varying vec3 normal;

void vertex() {
	world = VERTEX;
	normal = NORMAL;
}

void fragment() {
	float along = UV.x;
	float up = UV.y;
	float columns = vnoise(vec2(along * 0.11 + vnoise(vec2(along * 0.02, up * 3.0)) * 2.0, up * 2.2));
	float crack = vnoise(vec2(along * 0.45, up * 7.0 + along * 0.03));
	float strata = vnoise(vec2(along * 0.012, up * 17.0 + vnoise(vec2(along * 0.05, 0.0)) * 1.5));
	vec3 n = normalize(normal);
	if (dot(n, CAMERA_POSITION_WORLD - world) < 0.0) {
		n = -n;
	}
	float lit = smoothstep(-0.05, 0.45, dot(n, to_sun) + (columns - 0.5) * 1.3 + (crack - 0.5) * 0.5);
	vec3 c = mix(rock_shade, rock_lit, lit) * (0.82 + strata * 0.36);
	c *= 1.0 - smoothstep(0.66, 0.74, crack) * 0.3;
	// Painted: long strokes down the face, short ones along the beds.
	float dist = length(world - CAMERA_POSITION_WORLD);
	float fall = ground_dabs(vec2(up * 60.0, along) + 7.0, dist * 0.6, vec2(1.6, 0.34), 0.7);
	float bed = ground_dabs(vec2(along, up * 60.0), dist * 0.6, vec2(1.1, 0.34), 0.45);
	c *= 1.0 + fall * 0.38 + bed * 0.24;
	// Deep clefts between the buttresses.
	float cleft = smoothstep(0.6, 0.72, vnoise(vec2(along * 0.055 + vnoise(vec2(up * 5.0, along * 0.02)), up * 0.8)));
	c *= 1.0 - cleft * 0.5;
	// Sunny ribs.
	c = mix(c, rock_lit * 1.2, smoothstep(0.62, 0.7, vnoise(vec2(along * 0.09 + up * 1.3, up * 1.7 + 4.0))) * lit * 0.6);
	// Turf in thin ledges that follow the bedding, broken along their length.
	float beds = up * 9.0 + vnoise(vec2(along * 0.014, 2.0)) * 1.6 + along * 0.004;
	float ledged = (1.0 - smoothstep(0.07, 0.15, abs(fract(beds) - 0.5) + (crack - 0.5) * 0.12))
			* smoothstep(0.42, 0.55, vnoise(vec2(along * 0.06, floor(beds) * 7.0))) * (1.0 - smoothstep(0.35, 0.65, up));
	c = mix(c, ledge * (0.82 + crack * 0.3 + fall * 0.2), ledged * 0.9);
	// Fans of broken stone banked against the foot.
	float heap = 0.05 + pow(vnoise(vec2(along * 0.035, 8.0)), 2.0) * 0.22;
	if (up < heap + (crack - 0.5) * 0.04) {
		float a = ground_dabs(vec2(along, up * 90.0), dist * 0.6, vec2(0.9, 0.7), 0.8);
		float d = ground_dabs(vec2(along, up * 90.0) + 31.0, dist * 0.5, vec2(2.2, 1.6), 0.7);
		c = rock_lit * (1.12 + a * 0.3 + d * 0.22);
	}
	c = mix(c, ledge * (0.85 + crack * 0.3), 1.0 - smoothstep(0.02, 0.05, up + (crack - 0.5) * 0.06));
	// The glacier's lip: ragged, hanging down the face in tongues.
	float hang = 0.93 - pow(vnoise(vec2(along * 0.07, 3.0)), 3.0) * 0.32 - vnoise(vec2(along * 0.5, 9.0)) * 0.035;
	if (COLOR.r > 0.5 || up > hang) {
		// Seracs: leaning blocks, each its own blue, dark slots between.
		vec2 q = vec2(along / 5.0 + up * 3.0 + vnoise(vec2(along * 0.09, up * 5.0)) * 1.6, up * 17.0 + vnoise(vec2(along * 0.13, 2.0)) * 2.0);
		float tone = hash21(floor(q));
		vec2 f = fract(q);
		c = mix(ice_shade, ice, smoothstep(0.2, 0.75, tone + (f.y - 0.5) * 0.7 + (up - hang - 0.1) * 1.2));
		c *= 1.0 + fall * 0.14 + bed * 0.1;
		float slot = (1.0 - smoothstep(0.04, 0.12, f.x + (vnoise(vec2(q.y * 3.0, q.x)) - 0.5) * 0.12)) * step(0.45, hash21(floor(q) + 7.0));
		c = mix(c, ice_shade * 0.5, slot * 0.75);
		// Snow caps it.
		c = mix(c, foam, smoothstep(1.12, 1.16, up + (crack - 0.5) * 0.08));
	}
	for (int i = 0; i < 6; i++) {
		float d = along - falls[i] - (vnoise(vec2(up * 9.0, float(i))) - 0.5) * 3.0 - (1.0 - up) * 2.0;
		// Thin at the lip, spreading to spray at the foot.
		float wide = mix(8.0, 2.6, clamp(up, 0.0, 1.0));
		float a = 1.0 - smoothstep(wide * 0.4, wide, abs(d));
		if (a > 0.0 && up < 1.03) {
			float stream = vnoise(vec2(d * 1.6, up * 22.0 + TIME * 3.2)) * 0.6 + vnoise(vec2(d * 4.0, up * 60.0 + TIME * 6.0)) * 0.4;
			float white = a * smoothstep(0.3, 0.55, stream + (1.0 - smoothstep(0.0, 0.14, up)) * 0.4);
			c = mix(c, c * 0.6, a * 0.5);
			c = mix(c, foam, white);
		}
	}
	float far = smoothstep(150.0, 1500.0, length(world - CAMERA_POSITION_WORLD));
	ALBEDO = mix(weathered(c, cloud_shadow(world.xz, TIME)), vec3(0.3, 0.4, 0.5), far * 0.5);
}
