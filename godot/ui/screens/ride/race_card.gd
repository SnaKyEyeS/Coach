extends RefCounted
## What came of a race, on the page of the saved ride and in the calendar's
## pop-up: the core's two sentences and everybody's place in two columns, the
## rider's own line marked. It words and ranks nothing.

const Jersey := preload("res://ui/components/jersey.gd")

const NAME_WIDTH := 150
const VALUE_WIDTH := 92


## `race` is `ride_review.ride.race` (or `review.open.race`) as told.
static func card(race: Dictionary) -> Control:
	var review := CoreTypes.RaceReview.new(race)
	var result := review.race.result
	var half := ceili(result.size() / 2.0)
	var columns := UI.hbox(32)
	columns.name = "Standings"
	for part: Array in [result.slice(0, half), result.slice(half)]:
		var column := UI.vbox(3)
		for line: CoreTypes.RaceResultLine in part:
			column.add_child(_line(line))
		column.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		columns.add_child(column)
	var panel := UI.panel("Card", UI.vbox(6, [UI.paragraph(review.about_text, "H2", 1.2),
		UI.paragraph(review.setup_text, "Muted"), columns]))
	panel.name = "RaceCard"
	return panel


static func _line(line: CoreTypes.RaceResultLine) -> Control:
	var place := UI.label(str(line.rank), "SmallMuted")
	place.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	place.custom_minimum_size.x = 20
	var type := "Subtitle" if line.is_me else ""
	var who := UI.label(line.name, type)
	who.custom_minimum_size.x = NAME_WIDTH
	who.clip_text = true
	who.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	# His time or how far behind the winner; in its place, that he did not finish.
	var said := str(line.unfinished_text)
	if line.time != null:
		said = line.time.text if line.gap_text == null else str(line.gap_text)
	var value := UI.label(said, "SmallMuted" if line.time == null and not line.is_me else type)
	value.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	value.custom_minimum_size.x = VALUE_WIDTH
	var row := UI.hbox(10, [place, Jersey.Dot.new(Jersey.of(line.colour)), who, value])
	row.set_meta("me", line.is_me)
	return row
