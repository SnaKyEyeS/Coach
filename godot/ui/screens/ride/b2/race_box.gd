extends "res://ui/screens/ride/b2/piece.gd"
## The race at the top left, where the rail stands in a workout: the place, the
## lap and the distance to go, the groups on the road from front to back and
## what has just happened. While the field rolls out to the start the distance to
## it stands where the place will, and the riders in one row where the groups
## will. Once the rider is home, his result and those who are.
## It takes words and colours and knows nothing of the core.

const Jersey := preload("res://ui/components/jersey.gd")
const FinishMarks := preload("res://ui/components/finish_marks.gd")

const WIDTH := 324.0
const ROW := 40.0
const RESULT_ROW := 38.0
const GROUPS_TOP := 178.0
const RESULTS_TOP := 212.0
## The place and the field stand on one line, the field a little after the place.
const PLACE_Y := 80.0
const PLACE_SIZE := 88
const COUNT_SIZE := 26
const COUNT_AFTER := 10.0
## The mark of a place gained or lost has the box's upper right corner, above
## the line of the field: after "of 12" it lay on it.
const CHANGE_Y := 40.0
const CHANGE_SIZE := 24
## While the field rolls out the words after the large figure are longer than
## "of 12" and stand smaller; what says that it waits takes the line of both.
const NEUTRAL_WORD_SIZE := 20
const WAITS_SIZE := 28
## A boxed line under the groups.
const BOXED := 48.0
## The mark beside the distance to go stands at the card's right, level with the
## figure; a notice's own stands before its words.
const LEFT_MARK_Y := 136.0
const LEFT_MARK_WIDE := 24.0
const NOTICE_MARK_WIDE := 20.0
const NOTICE_SIZE := 22


## A group on the road, or a line of the result.
class Row extends RefCounted:
	var name := ""
	## The gap, or the time.
	var value := ""
	var is_me := false
	## More than one rider: three dots in place of a jersey.
	var is_several := false
	var jersey: Jersey
	## The place, in a result; "" on the road.
	var rank := ""


## The place and the field: "7th", "of 12"; while the field rolls out "320",
## "m to the start".
var rank_text := ""
var count_text := ""
## A change of place that is still news: "▲ 1"; "" for none.
var change_text := ""
var change_is_gain := false
var lap_text := ""
## The distance to go and the words after it: "17.4", "km to go".
var left_value := ""
var left_unit := ""
var rows: Array[Row] = []
## What just happened, who and what he did: "Anna", "attacks"; "" for nothing.
## A name too long for the line is cut, never what follows it. An attack is boxed.
var news_name := ""
var news_deed := ""
var news_jersey: Jersey
var news_is_attack := false
## While the field rolls out the large figure and the words after it are the
## distance to the start, and nobody has a place.
var is_neutral := false
## What is said when everybody waits for the rider, in their place; "" else.
var waits_text := ""
## What the core says has just happened to the race, boxed for as long as it
## tells it: "Racing", "Last kilometre", "Last lap"; "" for nothing. Its mark is
## the core's kind, or "".
var notice_text := ""
var notice_mark := ""
## The mark beside the distance to go, as the core tells it: "last_kilometre",
## "finish" or "".
var left_mark := ""
## After the finish: the rider's time (or what stands in its place), how far
## behind the winner, what to say to him and how many are still out.
var is_home := false
var time_text := ""
var gap_text := ""
var finish_text := ""
var riding_text := ""
## The colour of the rider's own jersey.
var own_colour := Tokens.jersey(0)


## The small line under the large one: the lap, or "Neutral start". While the
## large line says that the field waits or that he is held, the distance to the
## start has lost its place there and stands here, for that is when he looks for it.
func under_text() -> String:
	if waits_text and is_neutral:
		return "%s %s" % [rank_text, count_text]
	return lap_text


func design_height() -> float:
	if is_home:
		return RESULTS_TOP + rows.size() * RESULT_ROW + (40.0 if riding_text else 8.0)
	var boxed := int(not notice_text.is_empty()) + int(not news_name.is_empty())
	return GROUPS_TOP + rows.size() * ROW + 10.0 + boxed * BOXED


func paint() -> void:
	panel(box(0, 0, WIDTH, design_height()))
	if waits_text:
		words(16, PLACE_Y, waits_text, WAITS_SIZE, "warning", "semibold")
	else:
		var wide := words(16, PLACE_Y, rank_text, _place_size(), "ink", "semibold")
		write(Vector2(px(16 + COUNT_AFTER) + wide, px(PLACE_Y)), count_text, _count_size(), ink("soft"))
	if is_home:
		_paint_home()
		return
	if change_text:
		words(WIDTH - 16, CHANGE_Y, change_text, CHANGE_SIZE, "good" if change_is_gain else "warning", "semibold",
			HORIZONTAL_ALIGNMENT_RIGHT)
	words(16, 116, under_text(), 18, "soft")
	figure(16, 154, left_value, left_unit, 30)
	_paint_left_mark()
	_rule(170)
	var y := GROUPS_TOP
	for row in rows:
		if row.is_me:
			_own(y, ROW)
		_mark(row, 30, y + ROW / 2.0)
		var end := px(WIDTH - 16)
		if row.value:
			end -= words(WIDTH - 16, y + 26, row.value, 18, "ink", "medium", HORIZONTAL_ALIGNMENT_RIGHT) + px(10)
		words(50, y + 26, fit(row.name, 18, end - px(50)), 18, "ink", "semibold" if row.is_me else "regular")
		y += ROW
	y += 10.0
	if notice_text:
		_boxed(y)
		_paint_notice(y)
		y += BOXED
	if not news_name:
		return
	if news_is_attack:
		_boxed(y)
	else:
		_rule(y - 2)
	_dot(30, y + ROW / 2.0, news_jersey)
	var line := news_line()
	words(50, y + 26, " ".join(line), _news_size(), "ink" if news_is_attack else "soft", _news_weight())


## Where the mark beside the distance is drawn, in pixels; empty without one.
func left_mark_box() -> Rect2:
	if left_mark.is_empty():
		return Rect2()
	var wide := px(LEFT_MARK_WIDE)
	var high := wide * (0.9 if left_mark == "last_kilometre" else 1.0)
	return Rect2(px(WIDTH - 16) - wide, px(LEFT_MARK_Y) - high / 2.0, wide, high)


func _paint_left_mark() -> void:
	var area := left_mark_box()
	if left_mark == "last_kilometre":
		FinishMarks.triangle(self, area.position + Vector2(area.size.x / 2.0, 0), area.size.x)
	elif left_mark == "finish":
		FinishMarks.chequers(self, area, 4, 4)


func _paint_notice(y: float) -> void:
	var middle := WIDTH / 2.0
	if notice_mark == "last_kilometre":
		# The mark and the words are centred as one.
		var wide := advance(notice_text, NOTICE_SIZE, "semibold")
		var from := (px(WIDTH) - px(NOTICE_MARK_WIDE + 10.0) - wide) / 2.0
		FinishMarks.triangle(self, Vector2(from + px(NOTICE_MARK_WIDE) / 2.0, px(y + 11)), px(NOTICE_MARK_WIDE))
		write(Vector2(from + px(NOTICE_MARK_WIDE + 10.0), px(y + 27)), notice_text, NOTICE_SIZE, ink("ink"),
			"semibold")
	else:
		words(middle, y + 27, notice_text, NOTICE_SIZE, "ink", "semibold", HORIZONTAL_ALIGNMENT_CENTER)


func _boxed(y: float) -> void:
	Draw.rounded(self, box(8, y - 2, WIDTH - 16, 42), Tokens.ride("raised"), px(8), ink("ink"),
		maxi(1, int(px(2))))


## Where the place and the field are written, in pixels, each as high as its
## line of type.
func place_boxes() -> Array[Rect2]:
	var rank := _line_box(px(16), PLACE_Y, rank_text, _place_size(), "semibold")
	return [rank, _line_box(rank.end.x + px(COUNT_AFTER), PLACE_Y, count_text, _count_size(), "regular")]


## The size of the large figure. In a very small window type stops shrinking
## before the box does, and the words of a roll-out would leave the card: the
## figure gives way.
func _place_size() -> int:
	var size_name := PLACE_SIZE
	if is_neutral:
		var room := px(WIDTH - 24 - COUNT_AFTER) - advance(count_text, _count_size())
		while size_name > PLACE_SIZE / 2 and advance(rank_text, size_name, "semibold") > room:
			size_name -= 2
	return size_name


func _count_size() -> int:
	return NEUTRAL_WORD_SIZE if is_neutral else COUNT_SIZE


## Where the mark of a change of place is written, in pixels.
func change_box() -> Rect2:
	var left := px(WIDTH - 16) - advance(change_text, CHANGE_SIZE, "semibold")
	return _line_box(left, CHANGE_Y, change_text, CHANGE_SIZE, "semibold")


## A text from `left`, in pixels, on a baseline given in design units.
func _line_box(left: float, baseline: float, text: String, size_name: int, weight: String) -> Rect2:
	var high := fs(size_name)
	var font := Fonts.face(weight)
	return Rect2(left, px(baseline) - font.get_ascent(high), advance(text, size_name, weight),
		font.get_ascent(high) + font.get_descent(high))


func _news_size() -> int:
	return 20 if news_is_attack else 18


func _news_weight() -> String:
	return "semibold" if news_is_attack else "regular"


## What is written of what just happened: the name as far as there is room for
## it, then what he did.
func news_line() -> PackedStringArray:
	var room := px(WIDTH - 62) - advance(" " + news_deed, _news_size(), _news_weight())
	return PackedStringArray([fit(news_name, _news_size(), room, _news_weight()), news_deed])


func _paint_home() -> void:
	words(16, 152, time_text, 54, "ink", "medium")
	words(WIDTH - 16, 148, gap_text, 26, "soft", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
	words(16, 188, fit(finish_text, 16, px(WIDTH - 32)), 16, "soft")
	_rule(202)
	var y := RESULTS_TOP
	for row in rows:
		if row.is_me:
			_own(y, RESULT_ROW)
		words(40, y + 25, row.rank, 18, "muted", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		_mark(row, 56, y + RESULT_ROW / 2.0)
		var end := px(WIDTH - 16)
		end -= words(WIDTH - 16, y + 25, row.value, 18, "ink", "medium", HORIZONTAL_ALIGNMENT_RIGHT) + px(10)
		words(72, y + 25, fit(row.name, 18, end - px(72)), 18, "ink", "semibold" if row.is_me else "regular")
		y += RESULT_ROW
	if riding_text:
		words(16, y + 24, riding_text, 14, "muted")


func _rule(y: float) -> void:
	draw_rect(Rect2(at(16, y), Vector2(px(WIDTH - 32), maxf(px(1), 1.0))), Tokens.ride("edge"))


## The rider's own line, lit, with his colour at its left.
func _own(y: float, height: float) -> void:
	Draw.rounded(self, box(8, y, WIDTH - 16, height), Tokens.ride("raised"), px(6))
	Draw.corners(self, box(8, y, 6, height), own_colour, [int(px(6)), 0, 0, int(px(6))])


func _mark(row: Row, x: float, y: float) -> void:
	if not row.is_several:
		_dot(x, y, row.jersey)
		return
	for i in 3:
		Draw.dot(self, at(x - 6 + i * 6, y), px(4), ink("soft"))


## A jersey: a light edge, so that a dark one shows on the panel.
func _dot(x: float, y: float, jersey: Jersey) -> void:
	if jersey == null:
		return
	jersey.dot(self, at(x, y), px(6), Color(Tokens.ride("ink"), 0.7), px(1.5))
