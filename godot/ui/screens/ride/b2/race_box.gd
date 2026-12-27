extends "res://ui/screens/ride/b2/piece.gd"
## The race at the top left, where the rail stands in a workout: the place, the
## lap and the distance to go, the groups on the road from front to back and
## what has just happened. While the field rolls out to the start there is no
## place and no group: the card says so, with the riders and the distance to
## race. Once the rider is home, his result and those who are.
## It takes words and colours and knows nothing of the core.

const Jersey := preload("res://ui/components/jersey.gd")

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
## The neutral card: the baselines of the two lines that say so, its rule and
## the line under it.
const NEUTRAL_SIZE := 28
const NEUTRAL_Y := 46.0
const NEUTRAL_LINE := 36.0
const NEUTRAL_HEIGHT := 144.0
## A boxed line under the groups.
const BOXED := 48.0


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


## The place and the field: "7th", "of 12".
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
## While the field rolls out: what the core says of it, "" from the start on, and
## whether everybody waits for the rider.
var neutral_text := ""
var neutral_waits := false
## The word that the race has begun, boxed for as long as the core tells it.
var flag_text := ""
## After the finish: the rider's time (or what stands in its place), how far
## behind the winner, what to say to him and how many are still out.
var is_home := false
var time_text := ""
var gap_text := ""
var finish_text := ""
var riding_text := ""
## The colour of the rider's own jersey.
var own_colour := Tokens.jersey(0)


func design_height() -> float:
	if is_home:
		return RESULTS_TOP + rows.size() * RESULT_ROW + (40.0 if riding_text else 8.0)
	if neutral_text:
		return NEUTRAL_HEIGHT
	var boxed := int(not flag_text.is_empty()) + int(not news_name.is_empty())
	return GROUPS_TOP + rows.size() * ROW + 10.0 + boxed * BOXED


func paint() -> void:
	panel(box(0, 0, WIDTH, design_height()))
	if neutral_text and not is_home:
		_paint_neutral()
		return
	var wide := words(16, PLACE_Y, rank_text, PLACE_SIZE, "ink", "semibold")
	write(Vector2(px(16 + COUNT_AFTER) + wide, px(PLACE_Y)), count_text, COUNT_SIZE, ink("soft"))
	if is_home:
		_paint_home()
		return
	if change_text:
		words(WIDTH - 16, CHANGE_Y, change_text, CHANGE_SIZE, "good" if change_is_gain else "warning", "semibold",
			HORIZONTAL_ALIGNMENT_RIGHT)
	words(16, 116, lap_text, 18, "soft")
	figure(16, 154, left_value, left_unit, 30)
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
	if flag_text:
		_boxed(y)
		words(WIDTH / 2.0, y + 27, flag_text, 22, "ink", "semibold", HORIZONTAL_ALIGNMENT_CENTER)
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


func _boxed(y: float) -> void:
	Draw.rounded(self, box(8, y - 2, WIDTH - 16, 42), Tokens.ride("raised"), px(8), ink("ink"),
		maxi(1, int(px(2))))


func _paint_neutral() -> void:
	var colour := "warning" if neutral_waits else "ink"
	var y := NEUTRAL_Y
	for line in neutral_lines():
		words(16, y, line, NEUTRAL_SIZE, colour, "semibold")
		y += NEUTRAL_LINE
	_rule(100)
	words(16, 128, rank_text + " " + count_text, 18, "soft")
	words(WIDTH - 16, 128, left_value + " " + left_unit, 18, "soft", "regular", HORIZONTAL_ALIGNMENT_RIGHT)


## The core's sentence as it is written: on one line if it has the room, else
## broken between the two words that leave the longer line shortest, but never
## between a number and its unit.
func neutral_lines() -> PackedStringArray:
	var room := px(WIDTH - 32)
	if advance(neutral_text, NEUTRAL_SIZE, "semibold") <= room:
		return PackedStringArray([neutral_text])
	var said := neutral_text.split(" ")
	var best := PackedStringArray()
	var longest := INF
	for i in range(1, said.size()):
		if said[i - 1].is_valid_float():
			continue
		var lines := PackedStringArray([" ".join(said.slice(0, i)), " ".join(said.slice(i))])
		var wide := maxf(advance(lines[0], NEUTRAL_SIZE, "semibold"), advance(lines[1], NEUTRAL_SIZE, "semibold"))
		if wide < longest:
			longest = wide
			best = lines
	return PackedStringArray([fit(best[0], NEUTRAL_SIZE, room, "semibold"),
		fit(best[1], NEUTRAL_SIZE, room, "semibold")])


## Where the place and the field are written, in pixels, each as high as its
## line of type.
func place_boxes() -> Array[Rect2]:
	var rank := _line_box(px(16), PLACE_Y, rank_text, PLACE_SIZE, "semibold")
	return [rank, _line_box(rank.end.x + px(COUNT_AFTER), PLACE_Y, count_text, COUNT_SIZE, "regular")]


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
	jersey.dot(self, at(x, y), px(6), Color(Tokens.ride("ink"), 0.7), px(1.5))
