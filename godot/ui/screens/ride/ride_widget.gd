class_name RideWidget
extends Control
## A piece of the ride screen. It draws itself in design units scaled by `k`, so
## that text is rendered at its final size, and only redraws when what it shows
## has changed. `floating` pieces lie over the world, on panels the layout draws:
## numbers that are faded keep their ground.

## How often any piece was drawn, for measuring: only what changes is redrawn.
static var draws := 0

var k := 1.0
var floating := false
## Over a world, a piece that shares its panel or has a low one: drawn smaller.
var small := false
var edge := Color.TRANSPARENT
var live: Dictionary = {}
var setup: Dictionary = {}
var _key := "-"


func set_scale_factor(factor: float) -> void:
	k = factor
	queue_redraw()


func show_setup(ride_setup: Dictionary) -> void:
	setup = ride_setup
	queue_redraw()


func show_live(snapshot: Dictionary) -> void:
	live = snapshot
	var key := key_of(snapshot)
	if key != _key:
		_key = key
		queue_redraw()


## What the piece shows of a snapshot; it redraws when this changes.
func key_of(snapshot: Dictionary) -> String:
	return str(snapshot.hash())


func px(value: float) -> float:
	return value * k


## A type size; nothing gets smaller than can be read.
func fs(value: int) -> int:
	return maxi(11, int(round(value * k)))


func at(x: float, y: float) -> Vector2:
	return Vector2(x, y) * k


## A size or place for the plain screen, over a world, and over a world when small.
func pick(plain: float, over: float, when_small: float) -> float:
	return plain if not floating else when_small if small else over


## "The Larch Climb · lap 2 · 0.5 km · 24.3 km/h · 130 m climbed": where the rider
## is in the world called `place`, the distance that of the lap on a loop.
static func place_words(place: String, d: Dictionary) -> String:
	var parts := PackedStringArray([place])
	var lap: bool = d.get("lap") != null
	if lap:
		parts.append("lap %d" % (int(d.lap) + 1))
	var distance: Variant = d.get("lap_distance_m" if lap else "distance_m")
	if distance != null:
		parts.append(Format.km(distance))
	if d.get("speed_kmh") != null:
		parts.append(Format.one_decimal(d.speed_kmh) + " km/h")
	if d.get("climbed_m") != null:
		parts.append(Format.whole(d.climbed_m, "m") + " climbed")
	return " · ".join(parts)


## How far down the content starts in a piece taller than its design.
func rise(design_height: float) -> float:
	return maxf((size.y - px(design_height)) / 2.0, 0.0)


func _draw() -> void:
	draws += 1
	paint()


func paint() -> void:
	pass


func write(where: Vector2, text: String, size_name: int, colour: Color, weight := "regular",
		align := HORIZONTAL_ALIGNMENT_LEFT, spacing := 0) -> float:
	return Draw.text(self, where, text, fs(size_name), colour, weight, align, int(round(spacing * k)))


func advance(text: String, size_name: int, weight := "regular", spacing := 0) -> float:
	return Draw.width(text, fs(size_name), weight, int(round(spacing * k)))


## A zone tag: filled for what is, outlined for what is asked. Returns its width.
func chip(where: Vector2, zone: Variant, filled: bool) -> float:
	var text := "Z%d" % int(zone)
	var w := advance(text, 12, "semibold") + px(15 if filled else 16)
	var colour := Tokens.zone(zone) if filled else Tokens.zone_ink(zone)
	var rect := Rect2(where, Vector2(w, px(18)))
	Draw.rounded(self, rect, colour if filled else Color.TRANSPARENT, px(4),
		Color.TRANSPARENT if filled else colour, maxi(1, int(px(1))))
	write(Vector2(rect.get_center().x, rect.position.y + px(13.5)), text, 12,
		Tokens.c("on_zone") if filled else colour,
		"semibold", HORIZONTAL_ALIGNMENT_CENTER)
	return w
