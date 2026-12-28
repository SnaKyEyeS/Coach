extends VBoxContainer
## The week of today: its total and seven days. A day with one thing on it opens
## it, one with more opens them in one pop-up. Sessions are dragged to another
## day, and the line that undoes that has its place beside the total.

signal ride_wanted(id: String)
signal planned_wanted(card: Dictionary)
signal day_wanted(heading: String, cards: Array, entries: Array)

const Parts := preload("res://ui/screens/home/home_parts.gd")

var _drag: DragMove


## `high` is the least height of a day.
func _init(shell: Shell, week: CoreTypes.WeekStrip, high: float, drag: DragMove) -> void:
	_drag = drag
	add_theme_constant_override("separation", 6)
	var total := Parts.line(Format.text(week.raw, "totals_text"), "SmallMuted")
	var head := UI.hbox(12, [Parts.middle(UI.caps("This week")), Parts.middle(total), UndoLine.new(shell)])
	head.name = "WeekHead"
	add_child(head)
	var row := UI.hbox(6)
	for day in week.days:
		row.add_child(UI.expand(_day(day, high)))
	add_child(row)


func _day(day: CoreTypes.StripDay, high: float) -> Control:
	var label := UI.label(day.label, "Small")
	label.add_theme_color_override("font_color", Tokens.c("accent" if day.is_today else "text_soft"))
	if day.is_today:
		label.add_theme_font_override("font", Fonts.face("semibold"))
	label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	label.clip_text = true
	var box := UI.vbox(3, [label])
	var cards := day.calendar_day.cards
	var done := false
	var planned := false
	for card in cards:
		if card.status in [CoreTypes.CardStatus.DONE, CoreTypes.CardStatus.UNPLANNED]:
			done = true
		else:
			planned = true
	## What is on the day, under its name, and the picture of each.
	var content := UI.vbox(3)
	var pictures: Array[Control] = []
	if cards.is_empty():
		if day.calendar_day.empty_text != null:
			content.add_child(Parts.line(day.calendar_day.empty_text, "TinyMuted"))
	else:
		var shapes := UI.hbox(4)
		for card in cards:
			var picture := ProfileView.new(Parts.raw_blocks(card.blocks), 24, 1.0, 1.0)
			pictures.append(picture)
			shapes.add_child(UI.expand(picture))
		content.add_child(shapes)
		if day.title_text != null:
			content.add_child(Parts.line(day.title_text, "Small"))
		_facts(content, day)
	box.add_child(content)
	var state := "today" if day.is_today else ("done" if done and not planned else
		("planned" if planned else "empty"))
	var cell := DayBox.new(box, state)
	cell.custom_minimum_size = Vector2(60, high)
	_drag.calendar_day_target(cell, day.calendar_day.raw)
	if cards.is_empty():
		cell.set_meta("date", day.calendar_day.date)
		return cell
	var press := Pressable.new(cell)
	press.name = "Day " + day.calendar_day.date
	press.set_meta("focus_key", "day " + day.calendar_day.date)
	press.tooltip_text = Format.text({"text": day.title_text}, "text")
	if cards.size() > 1:
		var heading := day.heading_text
		var all: Array = day.calendar_day.raw.cards
		var entries: Array = day.raw.entries
		press.pressed.connect(func() -> void: day_wanted.emit(heading, all, entries))
		# Each is picked up by its own picture; a click on it is the day's.
		for i in cards.size():
			pictures[i].mouse_filter = Control.MOUSE_FILTER_PASS
			_lift(pictures[i], pictures[i], cards[i], day.calendar_day.date, cell)
		return press
	if cards[0].ride != null:
		var ride: String = cards[0].ride
		press.pressed.connect(func() -> void: ride_wanted.emit(ride))
	else:
		var card := cards[0].raw
		press.pressed.connect(func() -> void: planned_wanted.emit(card))
	_lift(content, press, cards[0], day.calendar_day.date, cell)
	return press


## The length and load, after what the calendar says of what was not ridden.
func _facts(content: Control, day: CoreTypes.StripDay) -> void:
	var row := UI.hbox(5)
	if day.status_text != null:
		var status := UI.label(day.status_text, "TinyMuted")
		status.add_theme_color_override("font_color", Tokens.c("warning"))
		row.add_child(status)
	if day.facts_text != null:
		row.add_child(Parts.line(day.facts_text, "TinyMuted"))
	if row.get_child_count() > 0:
		content.add_child(row)


## As in the calendar: a session is carried by its card, and the core says which.
func _lift(shown: Control, handle: Control, card: CoreTypes.CalendarCard, date: String,
		cell: Control) -> void:
	if card.session == null:
		return
	var carry: Variant = card.raw.get("drag")
	var data := {} if carry == null else {"move": "calendar", "date": date,
		"note": Format.text(carry, "note_text")}
	var raw := card.raw
	_drag.lift(shown, str(card.session), data, handle,
		func() -> SessionCard: return SessionCard.new(raw), cell)


## A day: what was done on the card's fill, what is planned in a dashed line,
## today in the accent's.
class DayBox extends PanelContainer:
	var _planned := false

	func _init(child: Control, state: String) -> void:
		_planned = state == "planned"
		var fill := Color.TRANSPARENT
		var edge := Tokens.c("line")
		if state == "done":
			fill = Tokens.c("card")
		elif state == "today":
			fill = Tokens.c("today")
			edge = Tokens.c("accent")
		elif _planned:
			edge = Color.TRANSPARENT
		add_theme_stylebox_override("panel", ThemeBuilder.pad(ThemeBuilder.box(fill, edge, 8), 9, 7))
		add_child(child)

	func _draw() -> void:
		if _planned:
			Draw.dashed_box(self, Rect2(Vector2.ZERO, size), Tokens.c("dashed"))
