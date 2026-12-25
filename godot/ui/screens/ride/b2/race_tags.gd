extends "res://ui/screens/ride/b2/piece.gd"
## Names over riders in the world: the one the rider follows, with the gap to his
## wheel, and one who attacks. Where a head is, the world says, frame by frame;
## a name whose head is not to be seen is left out.

const Jersey := preload("res://ui/components/jersey.gd")

const HEIGHT := 26.0
## From a head to the foot of its name.
const STEM := 18.0


class Tag extends RefCounted:
	var id := ""
	var name := ""
	## Said after the name: the gap, "0.8 m"; "" for none.
	var detail := ""
	var jersey: Jersey
	var is_attacking := false


## Who is to be named.
var wanted: Array[Tag] = []
## `func(id: String) -> Variant`: the head of a rider in this piece's pixels, or
## null if it is not to be seen.
var locate := Callable()
var _places: Array = []


func _ready() -> void:
	set_process(not wanted.is_empty())


func changed() -> void:
	set_process(not wanted.is_empty())
	_places = _find()
	super()


func _process(_delta: float) -> void:
	var found := _find()
	if found != _places:
		_places = found
		queue_redraw()


func _find() -> Array:
	return wanted.map(func(tag: Tag) -> Variant: return locate.call(tag.id) if locate.is_valid() else null)


## The box of each tag that is shown, in pixels, by the rider's id: a later one
## that would lie on an earlier one goes up.
func boxes() -> Dictionary:
	var placed := {}
	for i in wanted.size():
		if i >= _places.size() or _places[i] == null:
			continue
		var tag := wanted[i]
		var wide := px(34) + advance(tag.name, 16, "semibold")
		if tag.detail:
			wide += advance(" · " + tag.detail, 16)
		var head: Vector2 = _places[i]
		var rect := Rect2(head.x - wide / 2.0, head.y - px(STEM + HEIGHT), wide, px(HEIGHT))
		var moved := true
		while moved:
			moved = false
			for other: Rect2 in placed.values():
				if rect.intersects(other):
					rect.position.y = other.position.y - rect.size.y - px(4)
					moved = true
		placed[tag.id] = rect
	return placed


func paint() -> void:
	var placed := boxes()
	for i in wanted.size():
		var tag := wanted[i]
		if not placed.has(tag.id):
			continue
		var rect: Rect2 = placed[tag.id]
		var head: Vector2 = _places[i]
		var foot := Vector2(rect.get_center().x, rect.end.y)
		draw_line(foot, head - Vector2(0, px(4)), Color(Tokens.ride("shade"), 0.7), px(4))
		draw_line(foot, head - Vector2(0, px(4)), ink("ink"), px(2))
		Draw.rounded(self, rect, Color(panel_colour, 0.9), px(13),
			ink("ink") if tag.is_attacking else Tokens.ride("edge"),
			maxi(1, int(px(2 if tag.is_attacking else 1))))
		var dot := rect.position + Vector2(px(15), rect.size.y / 2.0)
		tag.jersey.dot(self, dot, px(5), Color(Tokens.ride("ink"), 0.7), px(1))
		var baseline := rect.position + Vector2(px(25), px(18.5))
		var wide := write(baseline, tag.name, 16, ink("ink"), "semibold")
		if tag.detail:
			write(baseline + Vector2(wide, 0), " · " + tag.detail, 16, ink("soft"))
