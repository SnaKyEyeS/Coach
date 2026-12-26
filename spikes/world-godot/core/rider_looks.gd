class_name RiderLooks
extends RefCounted
## What tells the riders of a field apart. The jersey goes by the colour index
## the application gives (the interface asks `jersey` and `own` for the same
## colours, which are stated here and nowhere else);
## everything else by the rider's id, so that he looks the same every time. No
## red, orange or coral, which is the rider's own (`OWN`, `OWN_IN`), no teal,
## which is his in White Rim, and no tan, brown or peach, in which a rider looks bare. None is
## any team's kit.

enum Pattern {PLAIN, BAND, STRIPE, HALVES, SLEEVES, YOKE}

## Surfaces of the rider's model, in the order of the shader's colours.
enum Slot {FRAME, BLACK, SHORTS, JERSEY, ACCENT, SKIN, HELMET, SHOE, RIM, SLEEVE, COUNT}

const INK := Color("#23262e")
const CREAM := Color("#f2eee2")

## The rider's own jersey without a world: on a page, and in a race seen from
## above.
const OWN := Color("#d9553a")
## And in each world, in its light and against its ground. Teal in White Rim: a
## red jersey is lost on red dirt.
const OWN_IN := {
	"balcony_road": "#e85f4c", "flemish_sky": "#ad3f2c", "hairpins": "#d9603f", "high_pasture": "#ad3f2c",
	"holloway": "#e8735a", "larch_climb": "#e8735a", "old_forest": "#d9603f", "poster_country": "#e8604c",
	"white_rim": "#1f8f90",
}

## [main, accent, pattern]; index 0 is for who has no other.
const JERSEYS := [
	[Color("#d8d4c8"), INK, Pattern.PLAIN],
	[Color("#f0c63a"), INK, Pattern.BAND],
	[Color("#2f5fc4"), CREAM, Pattern.PLAIN],
	[Color("#f3f0e6"), Color("#2c4f9e"), Pattern.BAND],
	[Color("#7d52a8"), CREAM, Pattern.SLEEVES],
	[Color("#3f9a4e"), CREAM, Pattern.STRIPE],
	[Color("#e884b6"), INK, Pattern.PLAIN],
	[Color("#7fc8ea"), Color("#1f3a6b"), Pattern.YOKE],
	[Color("#2b2e36"), Color("#f0c63a"), Pattern.STRIPE],
	[Color("#b2d63e"), INK, Pattern.SLEEVES],
	[Color("#b5338a"), Color("#f6d6ea"), Pattern.BAND],
	[Color("#aab0ba"), Color("#6a3f9a"), Pattern.HALVES],
	[Color("#b89a2c"), CREAM, Pattern.HALVES],
	[Color("#2a4480"), Color("#8fd0ee"), Pattern.BAND],
	[Color("#92d8b8"), Color("#2b5548"), Pattern.STRIPE],
	[Color("#25644b"), Color("#f0c63a"), Pattern.YOKE],
	[Color("#b9a7e6"), Color("#43326f"), Pattern.PLAIN],
	[Color("#6b7426"), Color("#f2eee2"), Pattern.BAND],
	[Color("#f3f0e6"), Color("#d96aa6"), Pattern.HALVES],
	[Color("#2f5fc4"), Color("#f0c63a"), Pattern.YOKE],
	[Color("#63305c"), Color("#92d8b8"), Pattern.STRIPE],
]
const SHORTS := [Color("#1b1d24"), Color("#222c48"), Color("#35373f"), Color("#1b1d24")]
const FRAMES := [Color("#e8e4da"), Color("#1d2126"), Color("#8fa6bd"), Color("#c3a960"), Color("#3f6f5a"), Color("#5a4a86")]
## Of the world's own skin colour, so that they sit in its light.
const SKINS := [Color(1.04, 1.03, 1.02), Color(1.0, 1.0, 1.0), Color(0.86, 0.8, 0.74), Color(0.7, 0.6, 0.52), Color(0.52, 0.42, 0.36)]


## A number from 0 to `n` - 1 that is the id's own for this trait: the same
## every time, and no more alike for "b1" and "b2" than for any other two.
static func pick(id: String, what: String, n: int) -> int:
	return (id + what).md5_buffer().decode_u32(0) % n


## The colour of the rider's own jersey in a world; "" for none.
static func own(world: String) -> Color:
	return Color(OWN_IN[world]) if OWN_IN.has(world) else OWN


## {"main", "accent", "pattern"} for a colour index of the application's.
static func jersey(colour: int) -> Dictionary:
	var i := 0 if colour <= 0 else 1 + (colour - 1) % (JERSEYS.size() - 1)
	var row: Array = JERSEYS[i]
	return {"main": row[0], "accent": row[1], "pattern": row[2]}


## {"colours": one per Slot, "pattern"} for one rider. `world` gives what is
## the world's: {"black", "rim", "shoe", "skin"}.
static func of(id: String, colour: int, world: Dictionary) -> Dictionary:
	var kit := jersey(colour if colour >= 0 else 1 + pick(id, "jersey", JERSEYS.size() - 1))
	var colours: Array[Color] = []
	colours.resize(Slot.COUNT)
	colours[Slot.FRAME] = FRAMES[pick(id, "frame", FRAMES.size())]
	colours[Slot.BLACK] = world.black
	colours[Slot.SHORTS] = SHORTS[pick(id, "shorts", SHORTS.size())]
	colours[Slot.JERSEY] = kit.main
	colours[Slot.ACCENT] = kit.accent
	colours[Slot.SKIN] = world.skin * SKINS[pick(id, "skin", SKINS.size())]
	colours[Slot.HELMET] = [CREAM, INK, kit.accent, kit.main][pick(id, "helmet", 4)]
	colours[Slot.SHOE] = [world.shoe, world.shoe, INK][pick(id, "shoe", 3)]
	colours[Slot.RIM] = world.rim
	colours[Slot.SLEEVE] = kit.accent if kit.pattern == Pattern.SLEEVES else kit.main
	return {"colours": colours, "pattern": kit.pattern}
