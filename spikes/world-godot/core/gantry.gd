class_name Gantry
extends RefCounted
## The banners across the road of a race: two posts and a beam, at the finish with
## a board that says FINISH over a chequered beam, at one kilometre to go with the
## flamme rouge, a small plain red pennant under the middle. One mesh of one
## material each, coloured in its vertices: each world says in what (`World.gantry_style`,
## `World.gantry_material`). One draw call for each gantry.
##
## A gantry is its own space: x across the road to the rider's right, y up from
## the road's middle, z back towards who rides up to it.

const FINISH := "finish"
const FLAMME_ROUGE := "flamme_rouge"

## Metres from the road's middle to a post's. The road is 3.24 m wide in every
## world (core/terrain.gd) and riders keep within 1.42 m of its middle.
const POST_AT := 2.25
## Over the road, the underside of the beam: above the eye of the highest camera
## (White Rim's, in a race: 4.6 m).
const UNDER := 5.4
const BEAM := 0.28
const BOARD := 0.85
const BOARD_WIDE := 3.4
const PENNANT_WIDE := 1.0
const PENNANT_HIGH := 0.9
const CORD := 0.08
## The posts are sunk so far under the road's level, to stand on the ground beside
## it also where that lies a little lower (tools/check_gantries.gd).
const FOOT := 0.8
const DEPTH := 0.16  ## of the beam and the board

## The colours as they are seen (sRGB); a world merges its own over these.
## `form`: "timber" (square posts, braces, pointed caps) or "steel" (tubes).
## `linear`: whether the material's shader takes the vertex colours as linear.
const STYLE := {"form": "timber", "linear": false,
	"post": Color("#6b4e2e"), "beam": Color("#6b4e2e"), "board": Color("#22301f"),
	"light": Color("#f4ecd0"), "dark": Color("#1d2418"), "letters": Color("#f4ecd0"),
	"red": Color("#e0362a")}

## FINISH in blocks: per letter its width and boxes [left, bottom, right, top] in
## parts of the letter's height.
const GLYPHS := {
	"F": [0.66, [[0.0, 0.0, 0.22, 1.0], [0.22, 0.79, 0.66, 1.0], [0.22, 0.42, 0.56, 0.61]]],
	"I": [0.22, [[0.0, 0.0, 0.22, 1.0]]],
	"N": [0.72, [[0.0, 0.0, 0.22, 1.0], [0.5, 0.0, 0.72, 1.0]]],
	"S": [0.66, [[0.0, 0.79, 0.66, 1.0], [0.0, 0.6, 0.22, 0.79], [0.0, 0.4, 0.66, 0.6],
		[0.44, 0.21, 0.66, 0.4], [0.0, 0.0, 0.66, 0.21]]],
	"H": [0.68, [[0.0, 0.0, 0.22, 1.0], [0.46, 0.0, 0.68, 1.0], [0.22, 0.4, 0.46, 0.6]]],
}
const LETTER_HIGH := 0.52
const LETTER_GAP := 0.16  ## of the height


## The highest point of a gantry of this kind.
static func top(kind: String) -> float:
	return UNDER + BEAM + (BOARD if kind == FINISH else 0.0)


## Where a gantry stands that is `s` metres along the route: across the road,
## upright, facing who comes.
static func placed(route: Route, s: float) -> Transform3D:
	return Transform3D(Basis.looking_at(route.forward(s), Vector3.UP), route.point(s))


static func mesh(kind: String, style: Dictionary, material: Material) -> ArrayMesh:
	var look := STYLE.duplicate()
	look.merge(style, true)
	return kit(kind, look).build(func(_n: String) -> Material: return material)


static func kit(kind: String, look: Dictionary) -> MeshKit:
	var made := MeshKit.new()
	var ink := func(name: String) -> Color:
		var c: Color = look[name]
		return c.srgb_to_linear() if look.linear else c
	var high := top(kind)
	for side: float in [-1.0, 1.0]:
		_post(made, side, high, look, ink)
	# The beam, from post to post.
	var half := POST_AT + 0.14
	made.box("g", Vector3(0, UNDER + BEAM / 2.0, 0), Vector3(half * 2.0, BEAM, DEPTH),
		ink.call("dark" if kind == FINISH else "beam"))
	if kind == FINISH:
		_chequers(made, half, ink.call("light"))
		_board(made, ink)
	else:
		_pennant(made, ink)
	return made


static func _post(made: MeshKit, side: float, high: float, look: Dictionary, ink: Callable) -> void:
	var x := side * POST_AT
	var colour: Color = ink.call("post")
	if look.form == "steel":
		made.tube("g", Vector3(x, -FOOT, 0), Vector3(x, high, 0), 0.1, 0.085, 8, colour)
		made.tube("g", Vector3(x, -0.05, 0), Vector3(x, 0.12, 0), 0.2, 0.15, 8, ink.call("dark"))
		made.box("g", Vector3(x, high + 0.07, 0), Vector3(0.2, 0.14, 0.2), ink.call("dark"))
		return
	made.box("g", Vector3(x, (high - FOOT) / 2.0, 0), Vector3(0.22, high + FOOT, 0.22), colour)
	# A knee brace from the post up to the beam.
	var lean := Basis(Vector3.BACK, side * PI / 4.0)
	made.box("g", Vector3(x - side * 0.36, UNDER - 0.34, 0), Vector3(0.11, 0.96, 0.11), colour, lean)
	# The cap, in two steps to a point.
	made.box("g", Vector3(x, high + 0.04, 0), Vector3(0.3, 0.08, 0.3), ink.call("dark"))
	made.box("g", Vector3(x, high + 0.13, 0), Vector3(0.16, 0.1, 0.16), ink.call("dark"))


## Light squares over the dark beam, two rows, on both its faces.
static func _chequers(made: MeshKit, half: float, light: Color) -> void:
	var cell := BEAM / 2.0
	var across := floori(half * 2.0 / cell)
	var left := -across * cell / 2.0
	for face: float in [1.0, -1.0]:
		var z := face * (DEPTH / 2.0 + 0.005)
		for row in 2:
			for column in across:
				if (row + column) % 2 == 0:
					_rect(made, left + column * cell, UNDER + row * cell, cell, cell, z, light)


static func _board(made: MeshKit, ink: Callable) -> void:
	var foot := UNDER + BEAM
	made.box("g", Vector3(0, foot + BOARD / 2.0, 0), Vector3(BOARD_WIDE, BOARD, DEPTH * 0.75), ink.call("board"))
	made.box("g", Vector3(0, foot + BOARD - 0.04, 0), Vector3(BOARD_WIDE + 0.08, 0.08, DEPTH), ink.call("light"))
	var wide := 0.0
	for letter in "FINISH":
		wide += float(GLYPHS[letter][0]) + LETTER_GAP
	wide = (wide - LETTER_GAP) * LETTER_HIGH
	var x := -wide / 2.0
	var y := foot + (BOARD - 0.08 - LETTER_HIGH) / 2.0
	var z := DEPTH * 0.75 / 2.0 + 0.006
	var colour: Color = ink.call("letters")
	for letter in "FINISH":
		var glyph: Array = GLYPHS[letter]
		for b: Array in glyph[1]:
			_rect(made, x + b[0] * LETTER_HIGH, y + b[1] * LETTER_HIGH, (b[2] - b[0]) * LETTER_HIGH,
				(b[3] - b[1]) * LETTER_HIGH, z, colour)
		if letter == "N":
			# Its slanting stroke, from the top of the left one to the foot of the right.
			made.quad("g", Vector3(x, y + LETTER_HIGH, z), Vector3(x + 0.27 * LETTER_HIGH, y + LETTER_HIGH, z),
				Vector3(x + 0.72 * LETTER_HIGH, y, z), Vector3(x + 0.45 * LETTER_HIGH, y, z), colour)
		x += (float(glyph[0]) + LETTER_GAP) * LETTER_HIGH


## A rectangle in a plane across the road, seen from the side its z is on.
static func _rect(made: MeshKit, x: float, y: float, wide: float, high: float, z: float, colour: Color) -> void:
	var a := Vector3(x, y + high, z)
	var b := Vector3(x + wide, y + high, z)
	var c := Vector3(x + wide, y, z)
	var d := Vector3(x, y, z)
	if z >= 0.0:
		made.quad("g", a, b, c, d, colour)
	else:
		made.quad("g", b, a, d, c, colour)


## The flamme rouge: a plain red triangle, point down, on a short cord.
static func _pennant(made: MeshKit, ink: Callable) -> void:
	made.box("g", Vector3(0, UNDER - CORD / 2.0, 0), Vector3(0.05, CORD, 0.05), ink.call("dark"))
	var head := UNDER - CORD
	var half := PENNANT_WIDE / 2.0
	var tip := head - PENNANT_HIGH
	var red: Color = ink.call("red")
	made.tri("g", Vector3(-half, head, 0.012), Vector3(half, head, 0.012), Vector3(0, tip, 0.012), red)
	made.tri("g", Vector3(half, head, -0.012), Vector3(-half, head, -0.012), Vector3(0, tip, -0.012), red)
