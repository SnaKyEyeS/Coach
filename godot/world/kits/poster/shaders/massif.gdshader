shader_type spatial;
render_mode unshaded, cull_back, fog_disabled;
// Far mountains: two flat tones per material, fading into the air towards
// their feet. UV.x > -9 marks ice: (-1..1 across, m along) with crevasse arcs.
uniform vec3 lit : source_color;
uniform vec3 shade : source_color;
uniform vec3 deep : source_color;
uniform vec3 foot_colour : source_color;
uniform vec3 light_dir = vec3(0.8, 0.45, 0.4);
uniform float foot_low = 60.0;
uniform float foot_high = 900.0;
uniform float air = 0.12;
uniform bool ice = false;
uniform vec3 margin : source_color = vec3(0.3, 0.27, 0.4);
// A level bar of haze lying against the mountain, between these heights.
uniform float band_low = 1e9;
uniform float band_high = 1e9;
uniform vec3 band_colour : source_color = vec3(0.9, 0.85, 0.8);

varying vec3 wp;
varying vec3 wn;

void vertex() {
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	wn = NORMAL;
	// Overlays (ice, scree, wood) are drawn a little towards the eye, so that
	// the flank under them never fights through.
	if (UV.x > -9.0) {
		VERTEX += normalize(CAMERA_POSITION_WORLD - wp) * (ice ? 75.0 : 45.0);
	}
}

void fragment() {
	float d = dot(normalize(wn), normalize(light_dir));
	vec3 col = d > 0.3 ? lit : d > -0.15 ? shade : deep;
	if (ice) {
		// Ice is one pale blue with its shaded flank; a few crevasses bow
		// across it, bellied downhill, closer together near the snout.
		col = UV.x > 0.3 + 0.12 * sin(UV.y * 0.006) ? shade : lit;
		float y = UV.y - (1.0 - UV.x * UV.x) * 70.0;
		float n = (y - 260.0) / 270.0;
		float a = abs(UV.x);
		if (n > 0.0 && n < 3.6 && fract(n) < 0.2 * (1.0 - a * a / 0.5) && a < 0.6) {
			col = deep;
		}
		// Ribs of dark rock along both sides, so that it lies in a trough.
		float ragged = 0.09 * sin(UV.y * 0.011) + 0.05 * sin(UV.y * 0.037 + UV.x * 3.0);
		if (a > 0.72 + ragged) {
			col = margin;
		}
		// The snout ends above the haze, in points.
		if (wp.y < 470.0 + 55.0 * abs(fract(UV.x * 2.3) - 0.5) * 2.0) {
			discard;
		}
	}
	col = mix(col, foot_colour, air);
	col = mix(col, foot_colour, 1.0 - smoothstep(foot_low, foot_high, wp.y));
	float band = step(band_low, wp.y) * step(wp.y, band_high);
	col = mix(col, band_colour, 0.3 * band);
	ALBEDO = col;
}
