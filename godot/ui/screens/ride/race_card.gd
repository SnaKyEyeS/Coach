extends RefCounted
## What came of a race, on the page of the saved ride and in the calendar's
## pop-up: the core's place and sentence and everybody's place in as many columns
## as there is room for, the rider's own line marked. It words and ranks nothing.

const Jersey := preload("res://ui/components/jersey.gd")

const VALUE_WIDTH := 82


## `race` is `ride_review.ride.race` (or `review.open.race`) as told, `world`
## the one it was ridden in by the ride's annotations, "" for none.
static func card(race: Dictionary, world := "") -> Control:
	var review := CoreTypes.RaceReview.new(race)
	var standings := Standings.new()
	standings.name = "Standings"
	for line: CoreTypes.RaceResultLine in review.race.result:
		standings.add_child(_line(line, world))
	# The place and who was there on one line: the rows below need the height.
	var placing := UI.label(review.placing_text, "H2")
	var setup := UI.paragraph(review.setup_text, "Muted", 1.2)
	setup.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var panel := UI.panel("Card", UI.vbox(6, [UI.hbox(14, [placing, setup]), standings]))
	panel.name = "RaceCard"
	return panel


static func _line(line: CoreTypes.RaceResultLine, world: String) -> Control:
	var place := UI.label(line.rank_number_text, "SmallMuted")
	place.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	place.custom_minimum_size.x = 20
	var who := UI.label(line.name)
	who.clip_text = true
	who.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	who.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var value := UI.label(line.result_text, "SmallMuted" if line.time == null and not line.is_me else "")
	value.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	value.custom_minimum_size.x = VALUE_WIDTH
	# His own line by its weight, not its size: the columns' rows stay in line.
	if line.is_me:
		for label: Label in [who, value]:
			label.add_theme_font_override("font", Fonts.face("semibold"))
	var row := UI.hbox(10, [place, Jersey.Dot.new(Jersey.of(line.colour, world)), who, value])
	row.set_meta("me", line.is_me)
	return row


## Its children in columns, read down the first and then the next, with rows of
## one height.
class Standings extends Container:
	const ROW := 20.0
	const BETWEEN := 2.0
	const GAP := 20.0
	## The narrowest a column is: its place, jersey, a short name and a time.
	const COLUMN := 215.0
	const MOST := 3

	var columns := 1

	func _get_minimum_size() -> Vector2:
		var rows := _rows()
		return Vector2(COLUMN, maxf(rows * (ROW + BETWEEN) - BETWEEN, 0.0))

	func _rows() -> int:
		return ceili(get_child_count() / float(columns))

	func _notification(what: int) -> void:
		if what != NOTIFICATION_SORT_CHILDREN:
			return
		var fitting := clampi(int((size.x + GAP) / (COLUMN + GAP)), 1, MOST)
		if fitting != columns:
			columns = fitting
			update_minimum_size()
		var rows := _rows()
		var wide := (size.x - GAP * (columns - 1)) / columns
		for i in get_child_count():
			@warning_ignore("integer_division")
			var at := Vector2((i / rows) * (wide + GAP), (i % rows) * (ROW + BETWEEN))
			fit_child_in_rect(get_child(i) as Control, Rect2(at, Vector2(wide, ROW)))
