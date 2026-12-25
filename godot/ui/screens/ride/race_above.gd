extends WorldSlot
## A race without a world, seen from above, in the place a world has behind the
## numbers: the road as a band up the screen, each rider a mark in his jersey at
## his place along and across it, the rider himself at a fixed height. Where the
## riders are between two tellings is the worlds' own reckoning (`RiderField`),
## and the road passes under them at his speed. It draws what `race_field` says
## and measures nothing.
##
## The road is a drawing, not a map: across it is stretched, so that riders side
## by side are seen apart.

const Field := preload("res://world/core/rider_field.gd")
const Jersey := preload("res://ui/components/jersey.gd")

## Of a 1920 by 1080 screen: pixels for a metre along the road and across it,
## half the band's width, and the height of the rider's front wheel.
const ALONG := 30.0
const ACROSS := 48.0
const HALF_ROAD := 144.0
const MINE_Y := 740.0
## A bicycle, in metres, and how far from the middle a mark may stand.
const BIKE_M := 1.75
const ASIDE_MOST := 2.8
## The road's own marks, so that it is seen to move.
const MARK_EVERY_M := 10.0
## Above this a rider is off the picture; he is told of at the head of the road.
const TOP := 40.0
## How many of those are listed one under another, if the core says how far.
const MOST_LINES := 5

const GROUND := Color("232b27")
const ROAD := Color("3c4046")
const EDGE_LINE := Color("c3cad680")
const CROSS_LINE := Color("ffffff14")
const BICYCLE := Color("0b0f14")
const HEAD := Color("d8d4c8")

var _field := Field.new()
## What the core says of how far a rider off the picture is, by his id.
var _gap_texts := {}
var _told := []


func _init() -> void:
	super()
	name = "RoadAbove"
	clip_contents = true


## The panels are the dark ones in both themes: the ground under them is.
func panel_colour() -> Color:
	return Color(Tokens.DARK.surface_float)


func apply(_live: Dictionary) -> void:
	pass


func set_room(_free: Rect2, _gap: Rect2) -> void:
	pass


func set_riders(list: Array) -> void:
	if list == _told:
		return
	_told = list.duplicate(true)
	_gap_texts.clear()
	for rider: Dictionary in list:
		if rider.get("gap_text") != null:
			_gap_texts[str(rider.id)] = str(rider.gap_text)
	_field.tell(list)
	queue_redraw()


func _process(delta: float) -> void:
	var moving := false
	for ride: Field.Ride in _field.riders.values():
		moving = moving or ride.speed > 0.0 or ride.age < Field.HOLD + Field.FADE \
			or not is_equal_approx(ride.aside, ride.told_aside)
	if not moving:
		return
	_field.advance(delta)
	queue_redraw()


func _scale() -> float:
	return minf(size.x / 1920.0, size.y / 1080.0)


func _me() -> Field.Ride:
	return _field.riders.get(Field.SELF)


## The front wheel of a rider, in this control's pixels; null without him or the
## rider himself, from whom everybody is placed.
func nose(id: String) -> Variant:
	var ride: Field.Ride = _field.riders.get(id)
	var me := _me()
	if ride == null or me == null:
		return null
	var k := _scale()
	return Vector2(size.x / 2.0 + clampf(ride.aside, -ASIDE_MOST, ASIDE_MOST) * ACROSS * k,
		size.y * MINE_Y / 1080.0 - (ride.along - me.along) * ALONG * k)


## Whether a rider's mark is on the picture.
func is_seen(id: String) -> bool:
	var at: Variant = nose(id)
	return at != null and at.y >= TOP * _scale() and at.y <= size.y - 20.0 * _scale()


## Where a name points to: the rider's head.
func head_point(id: String) -> Variant:
	if not is_seen(id):
		return null
	return nose(id) + Vector2(0, BIKE_M * ALONG * 0.26 * _scale() - 7.0 * _scale())


## Who is ahead of the picture, the nearest first.
func ahead_of_picture() -> Array[String]:
	var list: Array[String] = []
	for id: String in _field.riders:
		var at: Variant = nose(id)
		if at != null and at.y < TOP * _scale():
			list.append(id)
	list.sort_custom(func(a: String, b: String) -> bool: return _field.riders[a].along < _field.riders[b].along)
	return list


func _draw() -> void:
	var k := _scale()
	var middle := size.x / 2.0
	var half := HALF_ROAD * k
	draw_rect(Rect2(Vector2.ZERO, size), GROUND)
	draw_rect(Rect2(middle - half, 0, half * 2.0, size.y), ROAD)
	for side: float in [-1.0, 1.0]:
		draw_rect(Rect2(middle + side * (half - 8.0 * k) - 2.0 * k, 0, 4.0 * k, size.y), EDGE_LINE)
	var me := _me()
	var step := MARK_EVERY_M * ALONG * k
	var y := fposmod(size.y * MINE_Y / 1080.0 + (0.0 if me == null else me.along) * ALONG * k, step)
	while y < size.y and step > 1.0:
		draw_rect(Rect2(middle - half, y, half * 2.0, 2.0 * k), CROSS_LINE)
		y += step
	if me == null:
		return
	# The farthest first, the rider himself on top.
	var order: Array = _field.riders.values()
	order.sort_custom(func(a: Field.Ride, b: Field.Ride) -> bool: return a.along > b.along)
	order.erase(me)
	order.append(me)
	for ride: Field.Ride in order:
		var at: Vector2 = nose(ride.id)
		if at.y >= TOP * k and at.y <= size.y + BIKE_M * ALONG * k:
			_paint_rider(ride, at, k)
	_paint_ahead(k)


func _paint_rider(ride: Field.Ride, at: Vector2, k: float) -> void:
	var long := BIKE_M * ALONG * k
	var jersey := Jersey.of(ride.colour)
	draw_line(at, at + Vector2(0, long), BICYCLE, 5.0 * k, true)
	var body := Rect2(at + Vector2(-9.0 * k, long * 0.28), Vector2(18.0 * k, long * 0.45))
	var rim := Tokens.ride("ink") if ride.id == Field.SELF else BICYCLE
	Draw.rounded(self, body, jersey.main, 8.0 * k, rim, maxi(1, int(2.0 * k)))
	if jersey.is_two_tone():
		draw_rect(Rect2(body.position + Vector2(body.size.x * 0.5 - 3.0 * k, 3.0 * k),
			Vector2(6.0 * k, body.size.y - 6.0 * k)), jersey.accent)
	draw_circle(at + Vector2(0, long * 0.26), 7.0 * k, HEAD, true, -1.0, true)


## Those ahead of the picture, at the head of the road: with how far where the
## core says it, else their jerseys side by side.
func _paint_ahead(k: float) -> void:
	var ahead := ahead_of_picture()
	if ahead.is_empty():
		return
	var ink := Tokens.ride("ink")
	var middle := size.x / 2.0
	var told := ahead.filter(func(id: String) -> bool: return _gap_texts.has(id)).slice(0, MOST_LINES)
	var y := 38.0 * k
	for id: String in told:
		Jersey.of(_field.riders[id].colour).dot(self, Vector2(middle - 44.0 * k, y - 6.0 * k), 7.0 * k, Color(ink, 0.7), k)
		Draw.text(self, Vector2(middle - 28.0 * k, y), "▲ " + _gap_texts[id], int(20 * k), ink, "medium")
		y += 30.0 * k
	if not told.is_empty():
		return
	var apart := minf(20.0 * k, (HALF_ROAD * 2.0 - 60.0) * k / ahead.size())
	var x := middle - (ahead.size() * apart + 24.0 * k) / 2.0
	Draw.text(self, Vector2(x, y), "▲", int(20 * k), ink, "medium")
	x += 30.0 * k
	for id: String in ahead:
		Jersey.of(_field.riders[id].colour).dot(self, Vector2(x, y - 7.0 * k), 7.0 * k, Color(ink, 0.7), k)
		x += apart
