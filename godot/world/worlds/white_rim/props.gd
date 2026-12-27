extends RefCounted
## White Rim's plants and loose rock. Plants are kits/poster shapes; rocks are
## drawn by the land's own shader, so a block has the colour of the layer it
## lies on.

const Kit := preload("../../kits/poster/kit.gd")

const ROCK := Color(0.0, 0.0, 0.0)
const PALE := Color(0.5, 0.0, 0.0)  ## the White Rim's own rock


## A broken block about 1 across and `tall` high, sunk a little: a many-sided
## lump with flat faces.
static func block(colour: Color, tall: float, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 300 + variant * 7 + int(tall * 10.0)
	var v: Array[Vector3] = []
	for p: Vector3 in MeshKit._ICO_V:
		var q := p * rng.randf_range(0.75, 1.2)
		# Squared off above and below, as beds break.
		v.append(Vector3(q.x * 0.6, clampf(q.y, -0.5, 0.55) * tall + tall * 0.3, q.z * 0.55))
	for f in range(0, MeshKit._ICO_I.size(), 3):
		var a := v[MeshKit._ICO_I[f]]
		var b := v[MeshKit._ICO_I[f + 1]]
		var c := v[MeshKit._ICO_I[f + 2]]
		Kit.face(kit, a, b, c, (a + b + c) / 3.0 - Vector3(0, tall * 0.3, 0), colour)
	return kit


## A flat plate of rock, many-cornered, about 1 across.
static func plate(colour: Color, variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 350 + variant
	var top: Array[Vector3] = []
	var foot: Array[Vector3] = []
	var n := 7
	for i in n:
		var a := TAU * i / n + rng.randf_range(-0.3, 0.3)
		var r := rng.randf_range(0.32, 0.62)
		top.append(Vector3(cos(a) * r, 0.14, sin(a) * r))
		foot.append(Vector3(cos(a) * r * 1.12, -0.2, sin(a) * r * 1.12))
	for i in n:
		var j := (i + 1) % n
		Kit.panel(kit, foot[i], foot[j], top[j], top[i], (top[i] + top[j]) * 0.5, colour)
		Kit.face(kit, top[i], top[j], Vector3(0, 0.15, 0), Vector3.UP, colour)
	return kit


## A dome of stiff twigs on a dark heart, 1 across and 0.7 high.
static func bush(dark: Color, light: Color, twigs: int, variant: int, heart := true) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 400 + variant
	if heart:
		Kit.puff(kit, Vector3(0, 0.22, 0), 0.31, dark.darkened(0.12), dark, rng, 0.05, 2)
	for i in twigs:
		var a := TAU * i / twigs + rng.randf_range(-0.2, 0.2)
		var lift := rng.randf_range(0.05, 1.45)
		var out := Vector3(cos(a) * cos(lift), sin(lift), sin(a) * cos(lift))
		var side := out.cross(Vector3.UP).normalized() * (0.022 if twigs > 12 else 0.07)
		var from := Vector3(0, 0.12, 0) + out * 0.16
		var tip := Vector3(0, 0.12, 0) + out * rng.randf_range(0.42, 0.52)
		var c := light if i % 3 == 0 else dark
		Kit.face(kit, from - side, from + side, tip, out + Vector3.UP, Color(c.r, c.g, c.b, 0.6))
	return kit


## A desert juniper, 1 high: a twisted pale-barked trunk and dense dark clumps.
static func juniper(variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 500 + variant
	var trunk := Color("#5a3a30")
	for e: Array in [[Vector3(0.02, 0, 0), Vector3(-0.1, 0.42, 0.04), 0.07], [Vector3(-0.02, 0.1, 0), Vector3(0.17, 0.5, -0.03), 0.045]]:
		var a: Vector3 = e[0]
		var b: Vector3 = e[1]
		var w: float = e[2]
		for side: Vector3 in [Vector3(1, 0, 0), Vector3(0, 0, 1), Vector3(-1, 0, 0), Vector3(0, 0, -1)]:
			var across := side.cross(Vector3.UP) * w
			Kit.panel(kit, a + side * w - across, a + side * w + across, b + side * w * 0.5 + across * 0.5,
				b + side * w * 0.5 - across * 0.5, side, trunk)
	for e: Array in [[Vector3(0, 0.62, 0), 0.25], [Vector3(-0.22, 0.45, 0.06), 0.18], [Vector3(0.24, 0.55, -0.05), 0.2],
			[Vector3(0.05, 0.82, 0.02), 0.17], [Vector3(-0.14, 0.72, -0.08), 0.16], [Vector3(0.12, 0.38, 0.12), 0.14]]:
		Kit.puff(kit, e[0], e[1], Color("#22301f"), Color("#4d6336") if variant == 0 else Color("#586b3a"), rng, 0.05, 2)
	return kit


## Stiff blades from one foot, with a dead skirt: 1 high.
static func yucca(variant: int) -> MeshKit:
	var kit := MeshKit.new()
	var rng := RandomNumberGenerator.new()
	rng.seed = 600 + variant
	for i in 34:
		var a := rng.randf() * TAU
		var lift := rng.randf_range(0.2, 1.45)
		var out := Vector3(cos(a) * cos(lift), sin(lift), sin(a) * cos(lift))
		var side := out.cross(Vector3.UP).normalized() * 0.04
		var from := Vector3(0, 0.18, 0)
		var c := Color("#8b9a5a") if i % 3 == 0 else Color("#55663f")
		if lift < 0.35:
			c = Color("#a08a62")
		Kit.face(kit, from - side, from + side, from + out * rng.randf_range(0.6, 0.95), out + Vector3.UP, c)
	return kit
