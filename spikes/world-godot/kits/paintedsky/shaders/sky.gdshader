shader_type sky;

#include "../../../core/shaders/noise.gdshaderinc"
#include "skycolour.gdshaderinc"

void sky() {
	if (AT_CUBEMAP_PASS) {
		COLOR = sky_middle;
	} else {
		COLOR = sky_colour(EYEDIR, TIME);
	}
}
