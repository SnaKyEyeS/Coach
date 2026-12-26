extends RefCounted
## A rider's jersey as a mark: its main colour and, where the worlds dress him in
## two, the second one, so that riders whose main colour is the same are told
## apart. The colours are stated once, by the worlds (`RiderLooks`).

const Looks := preload("res://world/core/rider_looks.gd")
const Self := preload("res://ui/components/jersey.gd")

var main := Color.TRANSPARENT
var accent := Color.TRANSPARENT


func _init(first := Color.TRANSPARENT, second := Color.TRANSPARENT) -> void:
	main = first
	accent = second if second.a > 0.0 else first


## By the core's index; 0 is the rider himself, who has one colour: that of the
## world he rides in, "" without one.
static func of(index: int, world := "") -> Self:
	var colour := Tokens.jersey(index, world)
	if index <= 0:
		return Self.new(colour)
	var kit := Looks.jersey(index)
	return Self.new(colour, colour if kit.pattern == Looks.Pattern.PLAIN else kit.accent as Color)


func is_two_tone() -> bool:
	return not accent.is_equal_approx(main)


## A dot with a thin ring, without which a dark jersey is lost on a dark ground
## and a white one on a light ground. The right half is the second colour.
func dot(canvas: CanvasItem, centre: Vector2, radius: float, ring: Color, ring_width: float) -> void:
	canvas.draw_circle(centre, radius + ring_width, ring, true, -1.0, true)
	canvas.draw_circle(centre, radius, main, true, -1.0, true)
	if not is_two_tone():
		return
	var half := PackedVector2Array()
	for i in 13:
		half.append(centre + Vector2.from_angle(-PI / 2.0 + PI * i / 12.0) * radius)
	canvas.draw_colored_polygon(half, accent)
	half.append(half[0])
	canvas.draw_polyline(half, accent, 0.75, true)


## A dot on a page, in the theme's colours.
class Dot extends Control:
	var jersey: Self

	func _init(worn: Self) -> void:
		jersey = worn
		custom_minimum_size = Vector2(14, 14)
		size_flags_vertical = Control.SIZE_SHRINK_CENTER
		mouse_filter = Control.MOUSE_FILTER_IGNORE

	func _draw() -> void:
		jersey.dot(self, size / 2.0, 5.5, Tokens.c("muted"), 1.0)
