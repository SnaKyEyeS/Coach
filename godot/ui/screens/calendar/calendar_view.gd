extends VBoxContainer
## Weeks in order, the oldest on top: a column per weekday and one for the
## week's totals.

signal opened(ride: String)
signal planned_opened(card: Dictionary, date: String)

const DAYS := ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
const WEEK_WIDTH := 120
const DAY_HEIGHT := 214
## Below this width (design pixels) the week column and the margins give way, so
## that a day still holds its words.
const COMPACT_BELOW := 900.0

var _compact := false
var _drag: DragMove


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
			if card.get("ride") != null:
				opened.emit(str(card.ride))
			else:
				planned_opened.emit(card, str(day.date)))
		box.add_child(view)
		if card.get("session") != null:
			var carry: Variant = card.get("drag")
			_drag.lift(view, str(card.session), {} if carry == null else
				{"move": "calendar", "date": str(day.date), "note": Format.text(carry, "note_text")})
	panel.add_child(box)
	_takes(panel, day)
	return _cell(panel) as PanelContainer


## A day takes a card of another day if the core has words for it.
func _takes(panel: Control, day: Dictionary) -> void:
	var said := Format.text(day, "drop_text")
	var takes: bool = day.get("takes_drop", false)
	var date := str(day.date)
	var place := DragMove.Target.new(panel)
	place.is_origin = func(data: Dictionary) -> bool: return data.date == date
	place.takes = func(data: Dictionary) -> bool: return takes and data.date != date
	place.below = func(data: Dictionary) -> String:
		if said.is_empty():
			return ""
		return said + (" · " + str(data.note) if data.note else "")
	place.drop = func(data: Dictionary) -> Dictionary:
		return {"move_session": {"id": data.id, "to": date}}
	_drag.target(place)


func _totals(totals: Dictionary) -> Control:
	var time := Format.text(totals, "headline_text")
	var box := UI.vbox(4, [UI.label(time, "Subtitle") if time else null])
	for line in totals.detail_texts:
		box.add_child(UI.paragraph(str(line), "TinyMuted", 1.3))
	if time:
		box.get_child(0).add_theme_font_size_override("font_size", 15)
	return _week_cell(UI.margin(box, 8, 8))


func _legend() -> Control:
	var done := Swatch.new(false)
	var planned := Swatch.new(true)
	var row := UI.flow(18, [
		UI.hbox(6, [done, UI.label("Done", "TinyMuted")]),
		UI.hbox(6, [planned, UI.label("Planned", "TinyMuted")]),
		UI.label("Bars = shape of the session, coloured by training zone", "TinyMuted"),
	])
	return UI.margin(row, 8, 6)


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
