class_name RouteProfile
extends Control
## The heights of a route from its start to its end, as the preview's slices say
## them, coloured in its bands, with the names of its places above the road. It
## is a lap, or the whole of a road that has none.
##
## Over a race (`over_a_race`) the lap is repeated, a seam stands where each
## further one begins, and the marks stand as flags with their names, all in the
## metres the core gives. Where there is no preview the road is a level line.

## The places whose names it has room for, so that a map beside it can name the
## same ones.
signal named(names: PackedStringArray)
## A movable flag was dragged to other metres. The core decides where it lands.
signal moved(id: String, at_m: float)
## A movable flag was moved by an arrow: by `step_m`, back or on. Whoever sends
## it sees that it does get elsewhere, if there is anywhere to get.
signal nudged(id: String, step_m: float)
## A movable flag was pressed without being dragged, or chosen with Enter.
signal picked(id: String)

const FOOT := 16.0
const HEAD := 14.0
## The room the names of places take above the road.
const NAMES := 14.0
## A row of flags above the road; how many there are at least, and how much of
## the road is left below them where there are more.
const ROW := 14.0
const ROWS := 3
const ROAD := 24.0
## A flag's cloth and what parts it from its name.
const CLOTH := 9.0
## The widest a flag\'s name is written: a longer one is cut.
const NAME_WIDE := 160.0
const BESIDE := 12.0
## From this many laps on the seams say nothing.
const WORDLESS_LAPS := 7
## How near the pole the pointer takes a flag, and how far it goes before it is
## dragged.
const GRIP := 7.0
const DRAG_FROM := 3.0
## How far an arrow moves a flag, as a share of the profile.
const STEP := 0.01

var _preview: CoreTypes.RoutePreview
var _laps := 1
## The course's length over all laps; 0 where nothing is placed by metres.
var _length_m := 0.0
var _marks: Array[CoreTypes.RaceMark] = []
var _start_text := ""
var _end_text := ""
## Up to here, in the course's metres, the road is not part of the race: drawn
## muted.
var _from_m := 0.0
var _movable := false
## The flag under the pointer's button, where the pointer took it, and where it
## is now.
var _held := ""
var _pressed_at := 0.0
var _held_x := 0.0
var _dragging := false
## The flag the keys move.
var chosen := ""


func _init(preview: CoreTypes.RoutePreview) -> void:
	_preview = preview
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	custom_minimum_size = Vector2(40, 84 if preview == null or preview.landmarks.is_empty() else 84 + NAMES)
	resized.connect(queue_redraw)
	focus_entered.connect(_choose_first)
	focus_exited.connect(queue_redraw)


## Draws it for a race of so many laps. `marks` are the core's, over all laps;
## with `movable` those that can be are dragged. `length_m` is the course's over
## all laps, and `from_m` where the race begins on it.
func over_a_race(laps: int, length_m: float, marks: Array[CoreTypes.RaceMark], start_text: String,
		end_text: String, movable := false, from_m := 0.0) -> void:
	_from_m = from_m
	_laps = maxi(laps, 1)
	_length_m = length_m
	_marks = marks
	_start_text = start_text
	_end_text = end_text
	_movable = movable and not _flags_of().filter(func(one: CoreTypes.RaceMark) -> bool: return one.is_movable).is_empty()
	mouse_filter = Control.MOUSE_FILTER_PASS if not marks.is_empty() else Control.MOUSE_FILTER_IGNORE
	focus_mode = Control.FOCUS_ALL if _movable else Control.FOCUS_NONE
	queue_redraw()


## The keyboard is there: the first flag is chosen if none is.
func _choose_first() -> void:
	var movable := _movable_flags()
	if not movable.is_empty() and not movable.any(func(one: CoreTypes.RaceMark) -> bool: return one.id == chosen):
		chosen = movable[0].id
	queue_redraw()


func _movable_flags() -> Array[CoreTypes.RaceMark]:
	return _flags_of().filter(func(one: CoreTypes.RaceMark) -> bool: return one.is_movable)


func is_dragging() -> bool:
	return _dragging


## Whether it is a lap or a road as it stands, with nothing of a race on it.
func _is_plain() -> bool:
	return _laps == 1 and _marks.is_empty()


## The marks that are flags.
func _flags_of() -> Array[CoreTypes.RaceMark]:
	return _marks.filter(func(one: CoreTypes.RaceMark) -> bool: return one.kind != CoreTypes.MarkKind.LAP)


func _draw() -> void:
	var slices: Array[CoreTypes.Slice] = []
	if _preview != null:
		slices = _preview.slices
	if slices.is_empty() and _length_m <= 0.0:
		return
	var flags := _flags()
	var base := size.y - FOOT
	var head := HEAD if _preview == null or _preview.landmarks.is_empty() else HEAD + NAMES
	if not _is_plain():
		var rows := 0
		for flag in flags:
			rows = maxi(rows, int(flag.row) + 1)
		head = maxf(HEAD, rows * ROW + 6.0)
	var tall := base - head
	var top := PackedVector2Array()
	if slices.is_empty():
		var level := roundf(base - tall / 3.0)
		top = PackedVector2Array([Vector2(0, level), Vector2(size.x, level)])
	else:
		var count := slices.size()
		for lap in _laps:
			for i in count:
				top.append(Vector2(size.x * (lap * count + i) / (_laps * count),
					base - 3.0 - slices[i].from * (tall - 3.0)))
		top.append(Vector2(size.x, base - 3.0 - slices[-1].to * (tall - 3.0)))
	_fill(top, 0.0, 1.0, base, Color(Tokens.c("text"), 0.12))
	if _preview != null:
		for lap in _laps:
			for band in _preview.bands:
				_fill(top, (lap + band.from) / _laps, (lap + band.to) / _laps, base,
					Color(Tokens.ramp(band.steepness), 0.85))
	draw_polyline(top, Tokens.c("text_soft"), 1.5, true)
	if _length_m > 0.0:
		_fill(top, 0.0, _from_m / _length_m, base, Color(Tokens.c("bg"), 0.7))
	var font := Fonts.face("regular")
	var small := Tokens.size("tiny")
	var ink := Tokens.c("muted")
	if _is_plain() and _preview != null:
		_draw_landmarks(top, base)
		draw_string(font, Vector2(0, HEAD - 3.0), _preview.highest_text, HORIZONTAL_ALIGNMENT_RIGHT, size.x,
			small, ink)
	_draw_seams(head, base)
	_draw_flags(flags, base)
	var start := _start_text if _start_text or _preview == null else _preview.start_text
	var finish := _end_text if _end_text or _preview == null else _preview.end_text
	draw_string(font, Vector2(0, size.y - 3.0), start, HORIZONTAL_ALIGNMENT_LEFT, -1, small, ink)
	draw_string(font, Vector2(0, size.y - 3.0), finish, HORIZONTAL_ALIGNMENT_RIGHT, size.x, small, ink)


## A thin broken line where each further lap begins, and which it is.
func _draw_seams(head: float, base: float) -> void:
	if _length_m <= 0.0:
		return
	var font := Fonts.face("regular")
	var small := Tokens.size("tiny")
	for mark in _marks:
		if mark.kind != CoreTypes.MarkKind.LAP:
			continue
		var x := roundf(clampf(mark.at_m / _length_m, 0.0, 1.0) * size.x) + 0.5
		draw_dashed_line(Vector2(x, head), Vector2(x, base), Tokens.c("faint"), 1.0, 4.0)
		if _laps < WORDLESS_LAPS:
			draw_string_outline(font, Vector2(x + 5.0, head + small), mark.label, HORIZONTAL_ALIGNMENT_LEFT, -1,
				small, 4, Tokens.c("bg"))
			draw_string(font, Vector2(x + 5.0, head + small), mark.label, HORIZONTAL_ALIGNMENT_LEFT, -1, small,
				Tokens.c("muted"))


## Where each flag stands: {mark, x, row, from, to, left, name}. Its name goes
## to the right of the pole, or to the left where that has no room, in the
## highest row where it covers no other flag or name. Flags at one place share
## their pole, one under the other. Where no row is free it has no name (it is
## told when the pointer rests on it) and its cloth goes to whichever side of
## the lowest row has less on it.
func _flags() -> Array[Dictionary]:
	var placed: Array[Dictionary] = []
	if _length_m <= 0.0 or size.x <= 0.0:
		return placed
	var font := Fonts.face("medium")
	var font_size := Tokens.size("tiny")
	var rows := maxi(ROWS, int((size.y - FOOT - ROAD) / ROW))
	var all: Array[Dictionary] = []
	for mark in _flags_of():
		var x := clampf(mark.at_m / _length_m, 0.0, 1.0) * size.x
		if mark.id == _held and _dragging:
			x = _held_x
		all.append({"mark": mark, "x": x})
	all.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.x < b.x)
	for flag in all:
		var mark: CoreTypes.RaceMark = flag.mark
		var named := Draw.fit(mark.label, font_size, NAME_WIDE, "medium")
		var wide := BESIDE + font.get_string_size(named, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
		var spot := {}
		for row in rows:
			for left: bool in [false, true]:
				var from: float = flag.x - wide if left else float(flag.x)
				var to: float = flag.x if left else flag.x + wide
				if from < 0.0 and left or to > size.x and not left:
					continue
				if _is_free(placed, row, from, to, flag.x):
					spot = {"row": row, "from": from, "to": to, "left": left, "name": named}
					break
			if not spot.is_empty():
				break
		if spot.is_empty():
			var left: bool = flag.x + CLOTH > size.x or flag.x > CLOTH \
				and placed.filter(func(one: Dictionary) -> bool:
					return one.row == rows - 1 and absf(one.x - flag.x) < 2.0 and not one.left).size() > 0
			spot = {"row": rows - 1, "from": flag.x - (CLOTH if left else 0.0),
				"to": flag.x + (0.0 if left else CLOTH), "left": left, "name": ""}
		flag.merge(spot)
		placed.append(flag)
	return placed


## Whether a flag in `row` from `from` to `to`, its pole at `x`, covers nothing:
## a pole runs down through the rows below its own, but a pole that is shared
## covers none of those on it.
static func _is_free(placed: Array[Dictionary], row: int, from: float, to: float, x: float) -> bool:
	for other in placed:
		if absf(other.x - x) < 2.0:
			if other.row == row:
				return false
			continue
		if other.row == row and from < other.to + 4.0 and to > other.from - 4.0:
			return false
		if other.row < row and other.x > from - 2.0 and other.x < to + 2.0:
			return false
		if other.row > row and x > other.from - 2.0 and x < other.to + 2.0:
			return false
	return true


func _draw_flags(flags: Array[Dictionary], base: float) -> void:
	var font := Fonts.face("medium")
	var font_size := Tokens.size("tiny")
	# The chosen one last: nothing lies over it.
	var drawn := flags.duplicate()
	drawn.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
		return a.mark.id != chosen and b.mark.id == chosen)
	for flag: Dictionary in drawn:
		var mark: CoreTypes.RaceMark = flag.mark
		var is_chosen := _movable and has_focus() and mark.id == chosen
		var ink := Tokens.c("warning")
		var x := roundf(flag.x)
		var y: float = flag.row * ROW + 3.0
		var way := -1.0 if flag.left else 1.0
		# The one the keys move stands in a band of the accent; the flags
		# themselves are all alike.
		if is_chosen:
			draw_line(Vector2(x, y - 2.0), Vector2(x, base), Color(Tokens.c("accent"), 0.45), 8.0)
		draw_line(Vector2(x, y), Vector2(x, base), ink, 2.0)
		draw_colored_polygon(PackedVector2Array([Vector2(x, y), Vector2(x + way * CLOTH, y + 4.0),
			Vector2(x, y + 8.0)]), ink)
		if flag.name:
			var from: float = flag.from if flag.left else flag.x + BESIDE
			draw_string(font, Vector2(from, y + 8.0), flag.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size,
				Tokens.c("accent" if is_chosen else "text"))
		if is_chosen:
			draw_arc(Vector2(x, base), 4.0, 0.0, TAU, 16, Tokens.c("accent"), 2.0, true)


## The flag at a point: its pole or its name; with `movable` only one that can
## be moved.
func _flag_at(point: Vector2, movable := false) -> Dictionary:
	var found := {}
	var nearest := INF
	for flag in _flags():
		if movable and not (flag.mark as CoreTypes.RaceMark).is_movable:
			continue
		var away: float = absf(point.x - flag.x)
		var y: float = flag.row * ROW + 3.0
		# Its own cloth and name go before a pole that runs by.
		if point.x >= flag.from - 1.0 and point.x <= flag.to + 1.0 and point.y >= y - 2.0 and point.y <= y + ROW - 2.0:
			away = -1.0
		if away <= GRIP and away < nearest and point.y >= y:
			nearest = away
			found = flag
	return found


func _get_tooltip(at: Vector2) -> String:
	var flag := _flag_at(at)
	if flag.is_empty():
		return ""
	var mark: CoreTypes.RaceMark = flag.mark
	return "%s · %s" % [mark.label, mark.at_text]


func _gui_input(event: InputEvent) -> void:
	if not _movable:
		return
	var key := event as InputEventKey
	var button := event as InputEventMouseButton
	var motion := event as InputEventMouseMotion
	if key and key.pressed:
		_key(key)
	elif button and button.button_index == MOUSE_BUTTON_LEFT:
		if button.pressed:
			var flag := _flag_at(button.position, true)
			if flag.is_empty():
				return
			_held = (flag.mark as CoreTypes.RaceMark).id
			_pressed_at = button.position.x
			_held_x = flag.x
			_dragging = false
			chosen = _held
		elif _held:
			_release(button.position.x)
		accept_event()
	elif motion:
		if _held:
			if absf(motion.position.x - _pressed_at) > DRAG_FROM:
				_dragging = true
			if _dragging:
				_held_x = clampf(motion.position.x, 0.0, size.x)
				queue_redraw()
			accept_event()
		mouse_default_cursor_shape = Control.CURSOR_HSIZE \
			if _held or not _flag_at(motion.position, true).is_empty() else Control.CURSOR_ARROW


func _release(x: float) -> void:
	var id := _held
	var was_dragged := _dragging
	_held = ""
	_dragging = false
	queue_redraw()
	if not was_dragged:
		picked.emit(id)
		return
	var at_m := roundf(clampf(x / size.x, 0.0, 1.0) * _length_m)
	for mark in _marks:
		if mark.id == id and roundf(mark.at_m) != at_m:
			moved.emit(id, at_m)


## Up and down choose a flag, left and right move it, Enter opens it.
func _key(key: InputEventKey) -> void:
	var movable := _movable_flags()
	if movable.is_empty():
		return
	var at := 0
	for i in movable.size():
		if movable[i].id == chosen:
			at = i
	var mark: CoreTypes.RaceMark = movable[at]
	chosen = mark.id
	match key.keycode:
		KEY_UP, KEY_DOWN:
			chosen = movable[posmod(at + (1 if key.keycode == KEY_DOWN else -1), movable.size())].id
		KEY_LEFT, KEY_RIGHT:
			nudged.emit(mark.id, _length_m * STEP * (-1.0 if key.keycode == KEY_LEFT else 1.0))
		KEY_ENTER, KEY_KP_ENTER:
			if not key.echo:
				picked.emit(mark.id)
		_:
			return
	queue_redraw()
	accept_event()


## A hair from the road up to each place's name; a place whose name would cover
## the one before it, or the highest point's figure, is left out.
func _draw_landmarks(top: PackedVector2Array, base: float) -> void:
	var font := Fonts.face("medium")
	var font_size := Tokens.size("tiny")
	var names := PackedStringArray()
	var free_from := 0.0
	var free_to := size.x - font.get_string_size(_preview.highest_text, HORIZONTAL_ALIGNMENT_LEFT, -1,
		font_size).x - 10.0
	for one in _preview.landmarks:
		var share := one.at_m / _preview.length_m
		var x := clampf(share, 0.0, 1.0) * size.x
		var wide := font.get_string_size(one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
		var from := clampf(x - wide / 2.0, 0.0, maxf(size.x - wide, 0.0))
		if from < free_from or from + wide > free_to:
			continue
		free_from = from + wide + 10.0
		draw_line(Vector2(x, _height(top, share)), Vector2(x, HEAD), Color(Tokens.c("text"), 0.4), 1.0)
		draw_string(font, Vector2(from, HEAD - 3.0), one.name, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size,
			Tokens.c("text_soft"))
		names.append(one.name)
	named.emit(names)


## The height of the line at a share of the way.
func _height(top: PackedVector2Array, share: float) -> float:
	var at := clampf(share, 0.0, 1.0) * (top.size() - 1)
	var i := mini(int(at), top.size() - 2)
	return lerpf(top[i].y, top[i + 1].y, at - i)


func _fill(top: PackedVector2Array, from: float, to: float, base: float, colour: Color) -> void:
	from = clampf(from, 0.0, 1.0)
	to = clampf(to, 0.0, 1.0)
	if (to - from) * size.x < 0.5:
		return
	var shape := PackedVector2Array([Vector2(from * size.x, base), Vector2(from * size.x, _height(top, from))])
	for point in top:
		if point.x > from * size.x and point.x < to * size.x:
			shape.append(point)
	shape.append(Vector2(to * size.x, _height(top, to)))
	shape.append(Vector2(to * size.x, base))
	draw_colored_polygon(shape, colour)
