extends RefCounted
## shaders/noise.gdshaderinc in GDScript, for what has to agree with a shader
## (the fields of a map). In Vector3, whose numbers are as short as the GPU's.


static func hash21(p: Vector2) -> float:
	var q := Vector3(p.x, p.y, p.x) * 0.1031
	q -= q.floor()
	q += Vector3.ONE * q.dot(Vector3(q.y, q.z, q.x) + Vector3.ONE * 33.33)
	return fposmod((q.x + q.y) * q.z, 1.0)


static func vnoise(p: Vector2) -> float:
	var i := p.floor()
	var f := p - i
	f = f * f * (Vector2.ONE * 3.0 - 2.0 * f)
	return lerpf(lerpf(hash21(i), hash21(i + Vector2(1, 0)), f.x),
		lerpf(hash21(i + Vector2(0, 1)), hash21(i + Vector2(1, 1)), f.x), f.y)
