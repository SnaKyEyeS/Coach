// The value noise of core/shaders/noise.gdshaderinc from one texture fetch
// instead of four hashes: the lattice is baked (World._lattice), the smoothing
// is done on the coordinate and the sampler blends. Same look, period 256.

uniform sampler2D lattice : filter_linear, repeat_enable;

float tnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	f = f * f * (3.0 - 2.0 * f);
	return textureLod(lattice, (i + f + 0.5) / 256.0, 0.0).r;
}
