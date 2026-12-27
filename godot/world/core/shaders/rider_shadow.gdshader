shader_type spatial;
#include "rider_shadow.gdshaderinc"

void fragment() {
	ALBEDO = shadow_colour;
	ALPHA = shadow_strength * shadow_amount;
}
