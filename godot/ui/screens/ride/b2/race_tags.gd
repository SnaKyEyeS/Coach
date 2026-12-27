extends "res://ui/screens/ride/b2/piece.gd"
## Names over riders in the world: the one the rider follows, with the gap to his
## wheel, and one who attacks. Where a head is, the world says, frame by frame;
## a name whose head is not to be seen is left out.
##
## A name stands over its head. Where that would cover another name or anything
## that is to be kept clear, it takes the free place nearest to it, to a side
## before further along the road, with a line to its head. It stays there while
## that is free.

const Jersey := preload("res://ui/components/jersey.gd")

const HEIGHT := 26.0
## From a head to the foot of its name.
const STEM := 18.0
## The widest a name is written, in design units: a longer one is cut.
const NAME_WIDE := 200.0
## The nearest a tag comes to the edge of the screen.
const EDGE := 8.0
## Between two names, and between a name and what it keeps clear of.
const APART := 4.0
## A moved name goes back over its head once that is free with this to spare,
## so that it does not go to and fro.
const SPARE := 6.0
## The places a name is tried at: so many steps to a side and along the road,
## and how much a step along counts against one to a side.
const SIDE_STEPS := 6
const SIDE_STEP := 40.0
const ALONG_STEPS := 10
const ALONG_COSTS := 2.0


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
## `func() -> Array[Rect2]`: what no name may cover, in this piece's pixels.
var keep_clear := Callable()
## Each head as `locate` said it, and what is kept clear.
var _places: Array = []
var _clear: Array[Rect2] = []
## Where a name that is not over its head stands, from that head, by the id.
var _moved := {}


func _ready() -> void:
	set_process(not wanted.is_empty())


func changed() -> void:
	set_process(not wanted.is_empty())
	_look()
	super()


func _process(_delta: float) -> void:
	if _look():
		queue_redraw()


## Asks where the heads are and what is to be kept clear; true if either is new.
func _look() -> bool:
	var places := wanted.map(func(tag: Tag) -> Variant: return locate.call(tag.id) if locate.is_valid() else null)
	var clear: Array[Rect2] = []
	if keep_clear.is_valid() and not wanted.is_empty():
		clear = keep_clear.call()
	if places == _places and clear == _clear:
		return false
	_places = places
	_clear = clear
	return true


## A tag's name as it is written.
func shown_name(tag: Tag) -> String:
	return fit(tag.name, 16, px(NAME_WIDE), "semibold")


## The box of each tag that is shown, in pixels, by the rider's id: on the
## screen, on no other and on nothing that is kept clear.
func boxes() -> Dictionary:
	var placed := {}
	for i in wanted.size():
		if i >= _places.size() or _places[i] == null:
			continue
		var tag := wanted[i]
		var wide := px(34) + advance(shown_name(tag), 16, "semibold")
		if tag.detail:
			wide += advance(" · " + tag.detail, 16)
		placed[tag.id] = _place(tag.id, _places[i], Vector2(wide, px(HEIGHT)), placed.values())
	return placed


## Where the tag of this head stands, `taken` being the tags placed before it.
func _place(id: String, head: Vector2, box_size: Vector2, taken: Array) -> Rect2:
	var over := _on_screen(Vector2(head.x - box_size.x / 2.0, head.y - px(STEM + HEIGHT)), box_size)
	if _is_free(over, taken, px(SPARE) if _moved.has(id) else 0.0):
		_moved.erase(id)
		return over
	if _moved.has(id):
		var kept := _on_screen(head + _moved[id], box_size)
		if _is_free(kept, taken, 0.0):
			return kept
	for place in _places_near(head, box_size):
		var rect := _on_screen(place, box_size)
		if _is_free(rect, taken, 0.0):
			_moved[id] = rect.position - head
			return rect
	# No room anywhere: clear of the other names at least.
	var rect := over
	for other: Rect2 in taken:
		if rect.intersects(other):
			rect.position.y = other.position.y - rect.size.y - px(APART)
	return _on_screen(rect.position, box_size)


## Where a tag that cannot stand over its head may stand, the best first: beside
## it, right or left, at the head's height or over it, then further along.
func _places_near(head: Vector2, box_size: Vector2) -> Array[Vector2]:
	var over := Vector2(head.x - box_size.x / 2.0, head.y - px(STEM + HEIGHT))
	var across: Array[float] = [over.x]
	for i in SIDE_STEPS:
		across.append(head.x + px(14.0 + i * SIDE_STEP))
		across.append(head.x - px(14.0 + i * SIDE_STEP) - box_size.x)
	var along: Array[float] = [over.y, head.y - box_size.y / 2.0]
	for i in range(1, ALONG_STEPS + 1):
		along.append(over.y - i * (box_size.y + px(APART)))
		along.append(over.y + i * (box_size.y + px(APART)))
	var list: Array = []
	for y in along:
		for x in across:
			var place := Vector2(x, y)
			# How far the tag is from its head's side and from its own height.
			var cost := absf(clampf(head.x, x, x + box_size.x) - head.x) + absf(x + box_size.x / 2.0 - head.x) * 0.1 \
				+ absf(y - over.y) * ALONG_COSTS
			list.append([cost, list.size(), place])
	list.sort()
	var found: Array[Vector2] = []
	for one: Array in list:
		found.append(one[2])
	return found


## The box with its corner here, held on the screen.
func _on_screen(corner: Vector2, box_size: Vector2) -> Rect2:
	var room := (size - box_size - Vector2(px(EDGE), px(EDGE))).max(Vector2(px(EDGE), px(EDGE)))
	return Rect2(corner.clamp(Vector2(px(EDGE), px(EDGE)), room), box_size)


func _is_free(rect: Rect2, taken: Array, spare: float) -> bool:
	for other: Rect2 in taken:
		if rect.grow(spare + px(APART) / 2.0).intersects(other):
			return false
	for other in _clear:
		if rect.grow(spare).intersects(other):
			return false
	return true


func paint() -> void:
	var placed := boxes()
	for i in wanted.size():
		var tag := wanted[i]
		if not placed.has(tag.id):
			continue
		var rect: Rect2 = placed[tag.id]
		var head: Vector2 = _places[i]
		# From the tag's nearest point to the head: a stem under it, or the line
		# of a tag that was moved.
		var foot := Vector2(clampf(head.x, rect.position.x + px(13), rect.end.x - px(13)),
			clampf(head.y, rect.position.y, rect.end.y))
		var tip := head + (foot - head).limit_length(px(4))
		draw_line(foot, tip, Color(Tokens.ride("shade"), 0.7), px(4))
		draw_line(foot, tip, ink("ink"), px(2))
		Draw.rounded(self, rect, Color(panel_colour, 0.9), px(13),
			ink("ink") if tag.is_attacking else Tokens.ride("edge"),
			maxi(1, int(px(2 if tag.is_attacking else 1))))
		var dot := rect.position + Vector2(px(15), rect.size.y / 2.0)
		tag.jersey.dot(self, dot, px(5), Color(Tokens.ride("ink"), 0.7), px(1))
		var baseline := rect.position + Vector2(px(25), px(18.5))
		var wide := write(baseline, shown_name(tag), 16, ink("ink"), "semibold")
		if tag.detail:
			write(baseline + Vector2(wide, 0), " · " + tag.detail, 16, ink("soft"))
