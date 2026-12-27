shader_type spatial;
render_mode unshaded;
// The flat land out to the horizon. The mesh follows the eye; everything is
// painted from world position, so the move cannot be seen.

#include "../../../core/shaders/noise.gdshaderinc"
#include "weather.gdshaderinc"
#include "brush.gdshaderinc"
#include "fields.gdshaderinc"

varying vec3 world;

void vertex() {
	VERTEX.xz += floor(CAMERA_POSITION_WORLD.xz / 8.0) * 8.0;
	world = VERTEX;
}

void fragment() {
	float dist = length(world - CAMERA_POSITION_WORLD);
	ALBEDO = weathered(fields(world.xz, dist), cloud_shadow(world.xz, TIME));
}
