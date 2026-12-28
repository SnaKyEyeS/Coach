extends VBoxContainer
## The week of today: its total and seven days. A day with one thing on it opens
## it, one with more leads to the calendar.

signal ride_wanted(id: String)
signal planned_wanted(card: Dictionary, date: String)
signal calendar_wanted

const Parts := preload("res://ui/screens/home/home_parts.gd")


## `high` is the least height of a day.
func _init(week: CoreTypes.WeekStrip, high: float) -> void:
	add_theme_constant_override("separation", 6)
	var total := Format.text(week.raw, "totals_text")
	add_child(UI.hbox(12, [UI.caps("This week"), UI.label(total, "SmallMuted")]))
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
	if cards.is_empty():
		if day.calendar_day.empty_text != null:
			box.add_child(Parts.line(day.calendar_day.empty_text, "TinyMuted"))
	else:
		var shapes := UI.hbox(4)
		for card in cards:
			shapes.add_child(UI.expand(ProfileView.new(Parts.raw_blocks(card.blocks), 24, 1.0, 1.0)))
		box.add_child(shapes)
		if day.title_text != null:
			box.add_child(Parts.line(day.title_text, "Small"))
		if day.facts_text != null:
			box.add_child(Parts.line(day.facts_text, "TinyMuted"))
	var state := "today" if day.is_today else ("done" if done and not planned else
		("planned" if planned else "empty"))
	var cell := DayBox.new(box, state)
	cell.custom_minimum_size = Vector2(60, high)
	if cards.is_empty():
		cell.set_meta("date", day.calendar_day.date)
		return cell
	var press := Pressable.new(cell)
	press.name = "Day " + day.calendar_day.date
	press.set_meta("focus_key", "day " + day.calendar_day.date)
	press.tooltip_text = Format.text({"text": day.title_text}, "text")
	if cards.size() > 1:
		press.pressed.connect(func() -> void: calendar_wanted.emit())
	elif cards[0].ride != null:
		var ride: String = cards[0].ride
		press.pressed.connect(func() -> void: ride_wanted.emit(ride))
	else:
		var card := cards[0].raw
		var date := day.calendar_day.date
		press.pressed.connect(func() -> void: planned_wanted.emit(card, date))
	return press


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
