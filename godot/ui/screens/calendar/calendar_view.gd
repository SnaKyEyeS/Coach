extends VBoxContainer
## Weeks in order, the oldest on top: a column per weekday and one for the
## week's totals.

signal opened(ride: String)
signal planned_opened(card: Dictionary, date: String)
## The mark of a card was pressed: the difference of this id.
signal difference_wanted(id: String)

const DAYS := ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
const WEEK_WIDTH := 120
const DAY_HEIGHT := 214
## Below this width (design pixels) the week column and the margins give way, so
## that a day still holds its words.
const COMPACT_BELOW := 900.0

var _compact := false
var _drag: DragMove
## The cards of planned sessions, by the session.
var _sessions := {}
## The difference of each that differs, by the session.
var _differences := {}


func _init(calendar: Dictionary, compact: bool, drag: DragMove) -> void:
	_compact = compact
	_drag = drag
	add_theme_constant_override("separation", 6)
	var header := UI.hbox(6)
	for day in DAYS:
		header.add_child(_cell(UI.margin(UI.caps(day), 8, 0)))
	header.add_child(_week_cell(UI.margin(UI.caps("Week"), 8, 0)))
	add_child(header)
	var today: String = calendar.get("today", "")
	for week in calendar.get("weeks", []):
		var row := UI.hbox(6)
		for day in week.days:
			row.add_child(_day(day, day.date == today))
		row.add_child(_totals(week.totals))
		add_child(row)
	add_child(_legend())


## The heading of the column of the weeks' totals, which stands after Sunday's.
func week_heading() -> Control:
	return get_child(0).get_child(DAYS.size())


## The gap between two columns.
func column_gap() -> int:
	return (get_child(0) as Control).get_theme_constant("separation")


## Marks the cards of the sessions that differ, as `sync` tells them.
func mark(differences: Array) -> void:
	_differences.clear()
	for difference: Dictionary in differences:
		if difference.get("session") != null:
			_differences[str(difference.session)] = difference.id
	for session: String in _sessions:
		var view: SessionCard = _sessions[session]
		view.differs = _differences.has(session)


## Seven equal columns, whatever is in them.
func _cell(content: Control) -> Control:
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return content


func _week_cell(content: Control) -> Control:
	content.custom_minimum_size.x = 84 if _compact else WEEK_WIDTH
	return content


func _day(day: Dictionary, is_today: bool) -> PanelContainer:
	var panel := PanelContainer.new()
	var style := ThemeBuilder.box(Tokens.c("today" if is_today else "day"),
		Tokens.c("accent" if is_today else "line"), 8)
	panel.add_theme_stylebox_override("panel", ThemeBuilder.pad(style, 5 if _compact else 9, 9))
	panel.custom_minimum_size = Vector2(0, DAY_HEIGHT)
	panel.set_meta("date", day.date)
	var number := UI.label(str(day.label), "Small")
	number.add_theme_color_override("font_color", Tokens.c("accent" if is_today else "text_soft"))
	if is_today:
		number.add_theme_font_override("font", Fonts.face("semibold"))
	UI.expand(number)
	var head := UI.hbox(6, [number, UI.label("Today", "SmallMuted") if is_today else null])
	var box := UI.vbox(6, [head])
	for card in day.cards:
		var view := SessionCard.new(card)
		view.pressed.connect(func() -> void:
			if view.on_mark and view.differs:
				view.on_mark = false
				difference_wanted.emit(str(_differences[str(card.session)]))
			elif card.get("ride") != null:
				opened.emit(str(card.ride))
			else:
				planned_opened.emit(card, str(day.date)))
		box.add_child(view)
		if card.get("session") != null:
			_sessions[str(card.session)] = view
			var carry: Variant = card.get("drag")
			_drag.lift(view, str(card.session), {} if carry == null else
				{"move": "calendar", "date": str(day.date), "note": Format.text(carry, "note_text")}, panel)
			if card.status in ["planned", "missed"]:
				_drag.session_target(view, str(card.session))
		elif not (card.get("link_targets", []) as Array).is_empty():
			var links := {}
			for one: Dictionary in card.link_targets:
				links[str(one.session)] = one.offer
			_drag.lift(view, "ride %s" % card.ride, {"move": "ride", "date": str(day.date), "links": links},
				panel)
	panel.add_child(box)
	_drag.calendar_day_target(panel, day)
	return _cell(panel) as PanelContainer


func _totals(totals: Dictionary) -> Control:
	var time := Format.text(totals, "headline_text")
	var box := UI.vbox(4, [UI.label(time, "Subtitle") if time else null])
	for line in totals.detail_texts:
		box.add_child(UI.paragraph(str(line), "TinyMuted", 1.3))
	if time:
		box.get_child(0).add_theme_font_size_override("font_size", 15)
	var load := Format.text(totals, "load_text")
	if load:
		box.add_child(UI.paragraph(load, "TinyMuted", 1.3))
	box.add_child(LoadBar.new(totals.get("load_bar")))
	return _week_cell(UI.margin(box, 8, 8))


func _legend() -> Control:
	var done := Swatch.new(false)
	var planned := Swatch.new(true)
	var row := UI.flow(18, [
		UI.hbox(6, [done, UI.label("Done", "TinyMuted")]),
		UI.hbox(6, [planned, UI.label("Planned", "TinyMuted")]),
		UI.label("Shape and colour: the session's zones", "TinyMuted"),
	])
	return UI.margin(row, 8, 6)


## A week's load against the highest week shown: what was ridden, then what is
## still planned. It keeps its room without any.
class LoadBar extends Control:
	const HIGH := 5.0

	var _bar: Variant

	func _init(bar: Variant) -> void:
		_bar = bar
		name = "LoadBar"
		custom_minimum_size = Vector2(0, HIGH)

	func _draw() -> void:
		if _bar == null:
			return
		var done := size.x * float(_bar.done)
		var to_come := size.x * float(_bar.to_come)
		if done > 0.0:
			Draw.rounded(self, Rect2(0, 0, maxf(done, 2.0), HIGH), Tokens.c("accent"), 2)
		if to_come > 0.0:
			Draw.rounded(self, Rect2(done, 0, maxf(to_come, 2.0), HIGH), Color(Tokens.c("accent"), 0.35), 2)


class Swatch extends Control:
	var planned := false

	func _init(is_planned: bool) -> void:
		planned = is_planned
		custom_minimum_size = Vector2(22, 12)
		size_flags_vertical = Control.SIZE_SHRINK_CENTER

	func _draw() -> void:
		if planned:
			Draw.dashed_box(self, Rect2(Vector2.ZERO, size), Tokens.c("dashed"), 3)
		else:
			Draw.rounded(self, Rect2(Vector2.ZERO, size), Tokens.c("done_swatch"), 3)
