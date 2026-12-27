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
const FinishMarks := preload("res://ui/components/finish_marks.gd")

## Of a 1920 by 1080 screen: pixels for a metre along the road and across it,
## and the height of the rider's front wheel.
const ALONG := 30.0
const ACROSS := 48.0
const MINE_Y := 740.0
## A bicycle, in metres, and how near to the edge of the road a mark may stand.
const BIKE_M := 1.75
const EDGE_M := 0.2
## The road's own marks, so that it is seen to move.
const MARK_EVERY_M := 10.0
## Above this a rider is off the picture; he is told of at the head of the road.
const TOP := 40.0
## How many of those are listed one under another, if the core says how far; the
## rest are dots side by side. Those behind are told of this far above the foot,
## clear of the road's graph.
const MOST_LINES := 5
const FOOT := 96.0
## Below this far above the foot a rider is off the picture: the foot is the
## graph's and that telling's, and no bicycle reaches into it.
const BOTTOM := 172.0
## The line at one kilometre to go and each square of the finish's, of a 1920 by
## 1080 screen.
const FLAMME_LINE := 5.0
const CHEQUER := 8.0

const GROUND := Color("232b27")
const ROAD := Color("3c4046")
const EDGE_LINE := Color("c3cad680")
const CROSS_LINE := Color("ffffff14")
const BICYCLE := Color("0b0f14")
const CAR := Color("b8402e")
const GLASS := Color("27404c")
const SIGN := Color("ffd84a")
## The lead car's width, m: the worlds' cars are so wide.
const CAR_WIDE_M := 1.7
const HEAD := Color("d8d4c8")
## Half the width of a rider's mark, of a 1920 by 1080 screen.
const MARK_HALF := 10.0
## How far to either side of the middle what is told of those ahead reaches.
const TOLD_HALF := 70.0

var _field := Field.new()
## What the core says of how far a rider off the picture is, by his id.
var _gap_texts := {}
var _told := []
## The lines across the road: {kind, at_m}, as `set_gantries` says them.
var _lines: Array = []
## The lead car of a neutral start, gliding as the riders do, and how long it is.
var _lead := Field.new()
var _car_long := 0.0
## The road's width in metres, as the core says it; 6 until it has.
var _width_m := 6.0


func _init() -> void:
	super()
	name = "RoadAbove"
	clip_contents = true


func apply(live: Dictionary) -> void:
	set_car(car_of(live))


func set_car(car: Dictionary) -> void:
	if car.is_empty():
		if not _lead.riders.is_empty():
			_lead.tell([])
			queue_redraw()
		return
	_car_long = float(car.length_m)
	_lead.tell([{"id": "car", "along_m": car.rear_m, "aside_m": car.aside_m, "speed_mps": car.speed_mps}])
	queue_redraw()


## The lead car on the picture, in this control's pixels: its rear is at the
## foot. Null without one or without the rider himself, from whom it is placed.
func car_rect() -> Variant:
	var car: Field.Ride = _lead.riders.get("car")
	var me := _me()
	if car == null or me == null:
		return null
	var k := _scale()
	var wide := CAR_WIDE_M * ACROSS * k
	var rear := size.y * MINE_Y / 1080.0 - (car.along - me.along) * ALONG * k
	return Rect2(size.x / 2.0 + car.aside * ACROSS * k - wide / 2.0, rear - _car_long * ALONG * k, wide,
		_car_long * ALONG * k)


func set_room(_free: Rect2, _gap: Rect2) -> void:
	pass


func set_gantries(list: Array) -> void:
	if list == _lines:
		return
	_lines = list.duplicate(true)
	queue_redraw()


## The height on the picture of the line of this kind, "finish" or
## "flamme_rouge"; null without it or without the rider himself.
func line_y(kind: String) -> Variant:
	var me := _me()
	if me == null:
		return null
	for line: Dictionary in _lines:
		if line.kind == kind:
			return size.y * MINE_Y / 1080.0 - (float(line.at_m) - me.along) * ALONG * _scale()
	return null


func set_road_width(metres: float) -> void:
	if not is_equal_approx(metres, _width_m):
		_width_m = metres
		queue_redraw()


## Half the band's width, of a 1920 by 1080 screen.
func half_road() -> float:
	return _width_m / 2.0 * ACROSS


func set_riders(list: Array) -> void:
	if list == _told:
		return
	_told = list.duplicate(true)
	_gap_texts.clear()
	# Who is home is told of on the card and not drawn; the rider himself, from
	# whom everybody is placed, always is.
	var coming := list.filter(func(rider: Dictionary) -> bool:
		return str(rider.id) == Field.SELF or not rider.get("is_home", false))
	for rider: Dictionary in coming:
		if rider.get("gap_text") != null:
			_gap_texts[str(rider.id)] = str(rider.gap_text)
	_field.tell(coming)
	queue_redraw()


func _process(delta: float) -> void:
	var moving := false
	for ride: Field.Ride in _field.riders.values() + _lead.riders.values():
		moving = moving or ride.speed > 0.0 or ride.age < Field.HOLD + Field.FADE \
			or not is_equal_approx(ride.aside, ride.told_aside)
	if not moving:
		return
	_field.advance(delta)
	_lead.advance(delta)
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
	var most := _width_m / 2.0 - EDGE_M
	return Vector2(size.x / 2.0 + clampf(ride.aside, -most, most) * ACROSS * k,
		size.y * MINE_Y / 1080.0 - (ride.along - me.along) * ALONG * k)


## Whether a rider's mark is on the picture.
func is_seen(id: String) -> bool:
	var at: Variant = nose(id)
	return at != null and at.y >= TOP * _scale() and at.y <= size.y - BOTTOM * _scale()


## Where a name points to: the rider's head.
func head_point(id: String) -> Variant:
	if not is_seen(id):
		return null
	return nose(id) + Vector2(0, BIKE_M * ALONG * 0.26 * _scale() - 7.0 * _scale())


## The lead car's roof sign on the picture; null without a car.
func sign_rect() -> Variant:
	var found: Variant = car_rect()
	if found == null:
		return null
	var car: Rect2 = found
	var k := _scale()
	return Rect2(car.position.x + 6.0 * k, car.position.y + car.size.y * 0.48, car.size.x - 12.0 * k, 30.0 * k)


## What no name may cover: every rider's mark, the car's sign, what is told of
## those ahead, and the foot, which is the road graph's and of those behind.
func keep_clear() -> Array[Rect2]:
	var k := _scale()
	var list: Array[Rect2] = [Rect2(0, size.y - BOTTOM * k, size.x, BOTTOM * k)]
	for id: String in _field.riders:
		if is_seen(id):
			var at: Vector2 = nose(id)
			list.append(Rect2(at.x - MARK_HALF * k, at.y, MARK_HALF * 2.0 * k, BIKE_M * ALONG * k))
	var sign: Variant = sign_rect()
	if sign != null:
		list.append(sign)
	var ahead := ahead_of_picture()
	if not ahead.is_empty():
		var told := mini(ahead.filter(func(id: String) -> bool: return _gap_texts.has(id)).size(), MOST_LINES)
		var lines := told + (1 if ahead.size() > told else 0)
		list.append(Rect2(size.x / 2.0 - TOLD_HALF * k, 0, TOLD_HALF * 2.0 * k, (16.0 + lines * 30.0) * k))
	return list


## Who is ahead of the picture, the nearest first.
func ahead_of_picture() -> Array[String]:
	var list: Array[String] = []
	for id: String in _field.riders:
		var at: Variant = nose(id)
		if at != null and at.y < TOP * _scale():
			list.append(id)
	list.sort_custom(func(a: String, b: String) -> bool: return _field.riders[a].along < _field.riders[b].along)
	return list


## Who is behind the picture, the nearest first.
func behind_picture() -> Array[String]:
	var list: Array[String] = []
	for id: String in _field.riders:
		var at: Variant = nose(id)
		if at != null and at.y > size.y - BOTTOM * _scale():
			list.append(id)
	list.sort_custom(func(a: String, b: String) -> bool: return _field.riders[a].along > _field.riders[b].along)
	return list


## How far the core says this rider is; "" if it does not.
func gap_text(id: String) -> String:
	return _gap_texts.get(id, "")


func _draw() -> void:
	var k := _scale()
	var middle := size.x / 2.0
	var half := half_road() * k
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
	_paint_lines(middle, half, k)
	_paint_car(k)
	# The farthest first, the rider himself on top.
	var order: Array = _field.riders.values()
	order.sort_custom(func(a: Field.Ride, b: Field.Ride) -> bool: return a.along > b.along)
	order.erase(me)
	order.append(me)
	for ride: Field.Ride in order:
		var at: Vector2 = nose(ride.id)
		if at.y >= TOP * k and at.y <= size.y - BOTTOM * k:
			_paint_rider(ride, at, k)
	_paint_ahead(k)
	var behind := behind_picture()
	if not behind.is_empty():
		_paint_dots("▼", behind, size.y - FOOT * k, gap_text(behind[0]), k)


## The lead car from above, its sign across the roof, under the riders.
func _paint_car(k: float) -> void:
	var found: Variant = car_rect()
	if found == null:
		return
	var car: Rect2 = found
	if car.end.y < TOP * k or car.position.y > size.y:
		return
	var long := car.size.y
	for x: float in [car.position.x - 4.0 * k, car.end.x - 8.0 * k]:
		for y: float in [0.1, 0.68]:
			Draw.rounded(self, Rect2(x, car.position.y + long * y, 12.0 * k, long * 0.22), BICYCLE, 4.0 * k)
	Draw.rounded(self, car, CAR, 16.0 * k)
	# The windscreen, the rear window and the lamps.
	for pane: Array in [[0.24, 0.13], [0.8, 0.09]]:
		Draw.rounded(self, Rect2(car.position.x + 9.0 * k, car.position.y + long * pane[0], car.size.x - 18.0 * k,
			long * pane[1]), GLASS, 5.0 * k)
	for x: float in [car.position.x + 6.0 * k, car.end.x - 22.0 * k]:
		draw_rect(Rect2(x, car.end.y - 7.0 * k, 16.0 * k, 5.0 * k), FinishMarks.FLAMME)
	var sign: Rect2 = sign_rect()
	Draw.rounded(self, sign, BICYCLE, 4.0 * k, SIGN, maxi(1, int(3.0 * k)))
	Draw.text(self, Vector2(sign.get_center().x, sign.get_center().y + 8.0 * k), "RACE", int(22 * k), SIGN, "semibold",
		HORIZONTAL_ALIGNMENT_CENTER)


## The finish, chequered, and the last kilometre, red, across the road, under the
## riders.
func _paint_lines(middle: float, half: float, k: float) -> void:
	var finish: Variant = line_y("finish")
	if finish != null:
		var side := CHEQUER * k
		var across := maxi(1, int(round(half * 2.0 / side)))
		FinishMarks.chequers(self, Rect2(middle - half, float(finish) - side, half * 2.0, side * 2.0), across, 2)
	var flamme: Variant = line_y("flamme_rouge")
	if flamme != null:
		draw_rect(Rect2(middle - half, float(flamme) - FLAMME_LINE * k / 2.0, half * 2.0, FLAMME_LINE * k),
			FinishMarks.FLAMME)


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


## Those ahead of the picture, at the head of the road: the nearest one under
## another with how far, where the core says it, and whoever is left side by side.
func _paint_ahead(k: float) -> void:
	var ahead := ahead_of_picture()
	var ink := Tokens.ride("ink")
	var middle := size.x / 2.0
	var told := ahead.filter(func(id: String) -> bool: return _gap_texts.has(id)).slice(0, MOST_LINES)
	var y := 38.0 * k
	for id: String in told:
		Jersey.of(_field.riders[id].colour).dot(self, Vector2(middle - 44.0 * k, y - 6.0 * k), 7.0 * k, Color(ink, 0.7), k)
		Draw.text(self, Vector2(middle - 28.0 * k, y), "▲ " + _gap_texts[id], int(20 * k), ink, "medium")
		y += 30.0 * k
	var rest := ahead.filter(func(id: String) -> bool: return not id in told)
	if not rest.is_empty():
		_paint_dots("▲", rest, y, "", k)


## A row of jerseys after an arrow. How far the first of them is, if given,
## stands right after his, so that it is not read of them all.
func _paint_dots(arrow: String, ids: Array, y: float, said: String, k: float) -> void:
	var ink := Tokens.ride("ink")
	var apart := minf(20.0, 228.0 / ids.size()) * k
	var wide := ids.size() * apart + 24.0 * k
	if not said.is_empty():
		wide += Fonts.face("medium").get_string_size(said, HORIZONTAL_ALIGNMENT_LEFT, -1, int(20 * k)).x + 8.0 * k
	var x := size.x / 2.0 - wide / 2.0
	Draw.text(self, Vector2(x, y), arrow, int(20 * k), ink, "medium")
	x += 30.0 * k
	for i in ids.size():
		Jersey.of(_field.riders[ids[i]].colour).dot(self, Vector2(x, y - 7.0 * k), 7.0 * k, Color(ink, 0.7), k)
		x += apart
		if i == 0 and not said.is_empty():
			Draw.text(self, Vector2(x - apart + 12.0 * k, y), said, int(20 * k), ink, "medium")
			x += Fonts.face("medium").get_string_size(said, HORIZONTAL_ALIGNMENT_LEFT, -1, int(20 * k)).x + 8.0 * k
