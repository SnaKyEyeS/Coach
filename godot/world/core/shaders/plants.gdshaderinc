// What every shader that draws planted things includes. In vertex():
//
//     VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);
//
// Nothing looms at the eye, and levels of detail grow and shrink instead of
// swapping: Planting reads that a shader includes this file, widens its cells'
// drawing ranges and sets `lod_range` for each.

// Metres from the camera: grows from x to y, shrinks from z to w. All zero: off.
instance uniform vec4 lod_range;

float near_scale(vec3 at, vec3 eye) {
	return smoothstep(0.6, 2.5, distance(at, eye));
}

float lod_scale(vec3 at, vec3 eye) {
	float d = distance(at, eye);
	float s = lod_range.y > 0.0 ? smoothstep(lod_range.x, lod_range.y, d) : 1.0;
	return lod_range.w > 0.0 ? s * (1.0 - smoothstep(lod_range.z, lod_range.w, d)) : s;
}

float plant_scale(vec3 at, vec3 eye) {
	return near_scale(at, eye) * lod_scale(at, eye);
}
