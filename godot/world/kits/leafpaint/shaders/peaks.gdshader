shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// The mountains of kits/leafpaint/peaks.gd. Kind 0: snow against rock, painted
// from height and slope, with brush strokes down the fall of the faces and a
// glacier (COLOR.r, UV = across -1..1, metres along). Kind 1: a wooded spur.
// Kind 2: a bare spur with scree fans. Heights are above the massif's foot.

#include "../../../core/shaders/noise.gdshaderinc"

uniform int kind = 0;
uniform vec3 lit : source_color;
uniform vec3 shade : source_color;
uniform vec3 rock_lit : source_color;
uniform vec3 rock_shade : source_color;
uniform vec3 ice_lit : source_color;
uniform vec3 ice_line : source_color;
uniform vec3 haze : source_color;
uniform vec3 light_dir;
uniform float snow_line = 600.0;
uniform float foot_low = 100.0;
uniform float foot_high = 700.0;
uniform float air = 0.1;

varying vec3 local;
varying vec3 face;

void vertex() {
	local = VERTEX;
	face = normalize(MODEL_NORMAL_MATRIX * NORMAL);
}

void fragment() {
	vec3 n = normalize(face);
	// The sun from the side: one flank of every crest in light, the other not.
	float facing = dot(n, light_dir);
	float light = smoothstep(0.34, 0.46, facing + (vnoise(local.xz * 0.018) - 0.5) * 0.18);
	// Strokes that run down the face, long and thin.
	vec2 across = vec2(local.x * 0.8 + local.z * 0.6, local.y);
	float stroke = vnoise(across * vec2(0.055, 0.007));
	float fine = vnoise(across * vec2(0.14, 0.018) + 17.0);
	vec3 col;
	if (kind == 0) {
		float ragged = (vnoise(local.xz * 0.012) - 0.5) * 260.0 + (stroke - 0.5) * 420.0 + (fine - 0.5) * 140.0;
		// Snow lies high up and where it is not too steep to hold.
		float cover = (local.y - snow_line + ragged) / 260.0 + (n.y - 0.6) * 2.6;
		float snow = smoothstep(0.0, 0.12, cover);
		// Broken ribs of rock showing through, running down the face.
		float rib = vnoise(across * vec2(0.016, 0.0045) + vnoise(local.xz * 0.006) * 1.4);
		snow *= 1.0 - step(0.66, rib) * step(n.y, 0.68) * step(0.35, fine) * step(local.y, snow_line + 800.0);
		vec3 rock = mix(rock_shade, rock_lit, light);
		rock = mix(rock, rock_shade * 0.85, step(0.66, fine) * 0.5);
		vec3 white = mix(shade, lit, light);
		white = mix(white, mix(rock_lit, shade, 0.5), step(0.7, stroke) * step(0.5, fine) * (0.35 + 0.4 * (1.0 - light)));
		// The valley walls above the ice are bare rock.
		col = mix(rock, white, snow * (1.0 - step(0.55, COLOR.b + (fine - 0.5) * 0.5)));
		if (COLOR.r > 0.01) {
			float u = clamp(UV.x, -1.0, 1.0);
			float bow = UV.y + (1.0 - u * u) * 75.0 + vnoise(UV * vec2(2.3, 0.02)) * 26.0;
			// Crevasses: arcs across the tongue, bowed downhill, closer at the falls.
			float arc = fract(bow / 58.0);
			float crack = step(0.76, arc) * step(abs(u), 0.82) * step(0.42, vnoise(vec2(u * 3.0, floor(bow / 58.0) * 1.7)))
				* smoothstep(60.0, 180.0, UV.y);
			vec3 ice = mix(mix(shade, ice_lit, 0.55), ice_lit, smoothstep(0.2, 0.8, 1.0 - u * u));
			ice = mix(ice, ice_line, crack);
			// Dark moraines along its sides and one down the middle.
			float moraine = max(step(0.86, abs(u)), step(abs(u - 0.12), 0.035) * step(330.0, UV.y));
			ice = mix(ice, rock_shade, moraine * 0.75);
			col = mix(col, ice, step(0.5, COLOR.r));
		}
	} else if (kind == 1) {
		col = mix(rock_shade, rock_lit, light);
		// The wood itself: upright dabs, darker and lighter.
		float dab = vnoise(local.xz * vec2(0.1, 0.035) + local.y * vec2(0.02, 0.05));
		col *= 0.86 + step(0.52, dab) * 0.2 + step(0.7, vnoise(local.xz * 0.23)) * 0.1;
		if (COLOR.g > 0.5) {
			col = mix(rock_shade * 0.8, rock_lit, clamp(UV.x * 0.7 + step(0.7, UV.y) * 0.3, 0.0, 1.0));
		}
	} else {
		col = mix(rock_shade, rock_lit, light);
		// Pale fans of scree widening downhill, dark strokes of rock between.
		float fan = vnoise(vec2(local.x * 0.014 + sin(local.x * 0.004) * 2.0, local.y * 0.003));
		col = mix(col, lit, step(0.62, fan + (fine - 0.5) * 0.25) * 0.55);
		col = mix(col, rock_shade * 0.85, step(0.68, stroke) * 0.5);
	}
	float foot = 1.0 - smoothstep(foot_low, foot_high, local.y + (vnoise(local.xz * 0.004) - 0.5) * 240.0);
	ALBEDO = mix(col, haze, clamp(air + foot * 0.85, 0.0, 1.0));
}
