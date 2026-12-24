shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled;
// A red dirt two-track with pale slabs of bare rock. UV = (m across, m along).
#include "canyon.gdshaderinc"

varying vec3 wp;
varying float south;  // +1 where UV.x grows away from the wall

void vertex() {
	south = TANGENT.z < 0.0 ? -1.0 : 1.0;
	wp = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}

void fragment() {
	float x = UV.x;
	float s = UV.y;
	float near = 1.0 - smoothstep(30.0, 80.0, distance(wp, CAMERA_POSITION_WORLD));
	vec3 col = vec3(0.79, 0.41, 0.25);
	float wander = (vnoise(vec2(s / 9.0, 1.0)) - 0.5) * 0.25;
	float rut = 1.0 - smoothstep(0.2, 0.2 + fwidth(x), abs(abs(x - wander) - 0.68));
	col = mix(col, vec3(0.87, 0.52, 0.32), rut);
	// The crown between the ruts, and the edges: stones and crust.
	float grit = step(0.66, vnoise(vec2(x / 0.16, s / 0.2))) * (1.0 - rut);
	col *= 1.0 - 0.2 * grit * near * step(0.45, vnoise(vec2(x, s / 2.0)));
	float slab = facet(vec2(x / 1.3, s / 3.6)) * 0.7 + facet(vec2(x / 0.45, s / 0.9)) * 0.3;
	if (slab > 0.75 && vnoise(vec2(3.0, s / 70.0)) > 0.45) {
		col = slab > 0.78 ? vec3(0.85, 0.63, 0.45) : vec3(0.76, 0.48, 0.32);
	}
	float ragged = vnoise(vec2(s * 0.8, sign(x) * 4.0)) * 0.3 + vnoise(vec2(s * 2.7, sign(x))) * 0.12;
	col = mix(col, vec3(0.74, 0.36, 0.23), step(1.5 - ragged, abs(x)));
	// Seen from far off it is a pale line on the rock.
	col = mix(col, vec3(0.90, 0.60, 0.41), smoothstep(120.0, 500.0, distance(wp, CAMERA_POSITION_WORLD)));
	// On the wall, from a little way off: the shadow under the cut on the
	// inner side and crumbled rock along the drop, so that it reads as a shelf.
	float shelf = step(9.0, wp.y) * step(wp.y, 334.0) * smoothstep(25.0, 90.0, distance(wp, CAMERA_POSITION_WORLD));
	float u = x * south;
	col = mix(col, vec3(0.40, 0.16, 0.15), shelf * step(u, -0.55));
	col = mix(col, vec3(0.92, 0.68, 0.50), shelf * step(1.5 - ragged * 0.8, u));
	col = canyon_light(lin(col), vec3(0.0, 1.0, 0.0), wp);
	ALBEDO = canyon_air(col, wp, CAMERA_POSITION_WORLD);
}
