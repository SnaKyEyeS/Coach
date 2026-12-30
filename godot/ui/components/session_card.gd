class_name SessionCard
extends BaseButton
## A ride or a planned session in the calendar, as on intervals.icu: how long and
## how far, heart rate, power and load, the bar profile, the name.

const HEAD_PAD := 8.0
const PAD_X := 10.0
## The head is narrower inside, so that time and distance stand side by side.
const HEAD_X := 7.0
const STRIP := 26.0
## The mark of a card that differs from intervals.icu: its place in the top right
## corner, and the room around it that takes the pointer.
const MARK_AT := 12.0
const MARK := 4.5
const MARK_ROOM := 24.0

var card: Dictionary
## It differs from intervals.icu: it carries the mark.
var differs := false:
	set(on):
		if differs != on:
			differs = on
			queue_redraw()
## The last press was on the mark.
var on_mark := false
var _planned := false
var _metrics: Array = []  # [text, colour]
var _rows: Array = []
var _width := -1.0


func _init(data: Dictionary) -> void:
	card = data
	_planned = not data.status in ["done", "unplanned"]
	focus_mode = Control.FOCUS_ALL
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	clip_contents = true
	set_meta("focus_key", "card %s%s" % [data.get("ride"), data.get("session")])
	var n: Dictionary = data.numbers
	if not _planned:
		if n.get("average_heart_rate") != null:
			_metrics.append([str(n.average_heart_rate_text), Tokens.c("heart")])
		if n.get("normalized_power_w") != null:
			_metrics.append([str(n.normalized_power_text), Tokens.c("power")])
	elif data.status in ["missed", "skipped"]:
		_metrics.append([str(data.status_text), Tokens.c("warning")])
	if data.get("load_label") != null:
		_metrics.append([str(data.load_label), Tokens.c("text_soft")])
	tooltip_text = "%s, %s" % [data.title, Format.span(n.get("duration"))]
	var no_ftp := Format.text(n, "no_ftp_text")
	if no_ftp:
		tooltip_text += "\n" + no_ftp
	resized.connect(func() -> void:
		if size.x != _width:
			update_minimum_size()
			queue_redraw())
	mouse_entered.connect(queue_redraw)
	mouse_exited.connect(queue_redraw)


func mark_rect() -> Rect2:
	return Rect2(size.x - MARK_ROOM, 0, MARK_ROOM, MARK_ROOM)


## The mark is part of the card, so that it takes no drag from it: the press says
## which of the two was meant.
func _gui_input(event: InputEvent) -> void:
	var button := event as InputEventMouseButton
	if button != null and button.button_index == MOUSE_BUTTON_LEFT and button.pressed:
		on_mark = differs and mark_rect().has_point(button.position)
	elif event is InputEventKey:
		on_mark = false


## Inside a narrow day the words take the margin's room.
func _pad() -> float:
	return PAD_X if size.x <= 0.0 or size.x >= 90.0 else 5.0


func _head_height() -> float:
	return 36.0


func _distance() -> String:
	return Format.text(card.numbers, "distance_text")


## Whether the distance stands beside the time; in a narrow day it takes a line
## of its own below.
func _distance_in_head() -> bool:
	var time := Format.span(card.numbers.get("duration"))
	var wide := size.x if size.x > 0 else 120.0
	return Draw.width(time, 15, "medium") + 4.0 + Draw.width(_distance(), 12) <= wide - 2.0 - 2 * HEAD_X


func _metric_rows(width: float) -> Array:
	var rows := []
	var row := []
	var used := 0.0
	var metrics := _metrics.duplicate()
	if _distance() and not _distance_in_head():
		metrics.push_front([_distance(), Tokens.c("text_soft")])
	for metric in metrics:
		var w := Draw.width(metric[0], 12)
		if not row.is_empty() and used + 10.0 + w > width:
			rows.append(row)
			row = []
			used = 0.0
		used += w + (10.0 if not row.is_empty() else 0.0)
		row.append(metric)
	if not row.is_empty():
		rows.append(row)
	return rows


func _title_height(width: float) -> float:
	var lines := Fonts.face().get_multiline_string_size(card.title, HORIZONTAL_ALIGNMENT_LEFT, width, 12,
		4, TextServer.BREAK_MANDATORY | TextServer.BREAK_WORD_BOUND | TextServer.BREAK_ADAPTIVE)
	return ceilf(lines.y / Fonts.face().get_height(12)) * 16.0


## The strip and the gap under it; a ride without an FTP has none.
func _strip_room() -> float:
	return 0.0 if (card.blocks as Array).is_empty() else STRIP + 7.0


func _get_minimum_size() -> Vector2:
	var width := maxf((size.x if size.x > 0 else 120.0) - 2.0 - 2 * _pad(), 30.0)
	_width = size.x
	var rows := _metric_rows(width).size()
	var body := 8.0 + rows * 16.0 + (7.0 if rows else 0.0) + _strip_room() + _title_height(width) + 10.0
	return Vector2(40, 1 + _head_height() + body + 1)


func _draw() -> void:
	var rect := Rect2(Vector2.ZERO, size)
	var inner := rect.grow(-1)
	var hot := is_hovered()
	if _planned:
		if hot:
			Draw.rounded(self, rect, Color(Tokens.c("text"), 0.05), 8)
		var edge := Tokens.c("dashed")
		Draw.dashed_box(self, rect, edge)
	else:
		Draw.rounded(self, rect, Tokens.c("card_hover" if hot else "card"), 8, Tokens.c("line"))
		Draw.corners(self, Rect2(inner.position, Vector2(inner.size.x, _head_height())),
			Tokens.c("card_head"), [7, 7, 0, 0])
	if has_focus(true):
		draw_style_box(ThemeBuilder.focus_ring(8), rect)
	var x := 1.0 + HEAD_X
	var right := size.x - 1.0 - HEAD_X
	var base := 1.0 + HEAD_PAD + 15.0
	var time := Format.span(card.numbers.get("duration"))
	Draw.text(self, Vector2(x, base), time, 15, Tokens.c("text"), "medium")
	if _distance() and _distance_in_head():
		Draw.text(self, Vector2(right, base), _distance(), 12, Tokens.c("text_soft"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT)
	x = 1.0 + _pad()
	right = size.x - 1.0 - _pad()
	var y := 1.0 + _head_height() + 8.0
	var width := right - x
	var rows := _metric_rows(width)
	for row in rows:
		var at := x
		for metric in row:
			at += Draw.text(self, Vector2(at, y + 12.0), metric[0], 12, metric[1]) + 10.0
		y += 16.0
	if rows:
		y += 7.0
	Draw.blocks(self, Rect2(x, y, width, STRIP), card.blocks, 1.0, 1.0)
	y += _strip_room()
	draw_multiline_string(Fonts.face(), Vector2(x, y + 12.0), card.title, HORIZONTAL_ALIGNMENT_LEFT,
		width, 12, 4, Tokens.c("text"),
		TextServer.BREAK_MANDATORY | TextServer.BREAK_WORD_BOUND | TextServer.BREAK_ADAPTIVE)
	if differs:
		Draw.dot(self, Vector2(size.x - MARK_AT, MARK_AT), MARK, Tokens.c("warning"))
