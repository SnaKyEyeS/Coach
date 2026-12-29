extends ScrollContainer
## The page after a ride that was saved: the ride on the left, what is asked of
## the rider on the right. `ride` is the saved ride as `ride_review` has it.

const SessionPopover := preload("res://ui/components/session_popover.gd")
const RaceCard := preload("res://ui/screens/ride/race_card.gd")

signal done
signal upload_answered(id: String, send: bool)
## An offer's command, to be sent as it is.
signal command_wanted(command: Variant)
signal coach_wanted
## A command of the chat's beside the coach's look at the ride.
signal coach_command(command: Dictionary)
signal fit_wanted(id: String)
signal proposal_answered(id: String, accept: bool)

const RIGHT_WIDTH := 360
## Under this height (design pixels) the chart is lower and the Strava question
## stands with the other ways out.
const LOW := 660.0
## The chart's height. In a low window it takes what is left while the page fits,
## down to the least; where the page scrolls anyway it is given more to be read.
const CHART_FULL := 180.0
const CHART_LEAST := 70.0
const CHART_SCROLLING := 110.0

var _rating: RideRating
## The chart's plot (none for a ride without power), and the two columns.
var _plot: Control
var _main: Control
var _aside: Control
## The coach's look at the ride, or null.
var _look: Control
## The columns with the margin around them.
var _content: Control
var _narrow := false
var _asks_below := false


## `end` is how the ride ended; `proposals` those that wait and came of it.
func _init(end: Dictionary, ride: Dictionary, proposals: Array, has_fit: bool, narrow: bool,
		low: bool) -> void:
	name = "Summary"
	size_flags_vertical = Control.SIZE_EXPAND_FILL
	horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	set_meta("scroll_key", "summary")
	var columns := BoxContainer.new()
	columns.vertical = narrow
	columns.add_theme_constant_override("separation", 24)
	_narrow = narrow
	# A low window has the Strava question with the other ways out, under the
	# ride. Not beside a race's card, which needs that height: there the right
	# column has the room.
	_asks_below = low and (narrow or not ride.get("race") is Dictionary)
	_main = _left(end, ride, low)
	columns.add_child(UI.expand(_main))
	var right := _right(end, ride, proposals, has_fit, low)
	if not narrow:
		right.custom_minimum_size.x = RIGHT_WIDTH
	right.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	columns.add_child(right)
	_aside = right
	_content = UI.margin(columns, 24, 16 if low else 24)
	add_child(UI.expand(_content))
	ShownRings.on(self)

	if low and _plot:
		# What the columns need is known once their words are wrapped, and again
		# whenever it changes.
		for node: Control in [self, _main, _aside]:
			node.resized.connect(_fit_chart, CONNECT_DEFERRED)
			node.minimum_size_changed.connect(_fit_chart, CONNECT_DEFERRED)


func _fit_chart() -> void:
	var content := _content
	var margins := content.get_combined_minimum_size().y - (content.get_child(0) as Control).get_combined_minimum_size().y
	var least := _plot.custom_minimum_size.y
	# Side by side the chart shares a column's height only; one under the other,
	# the whole page's.
	var taken := (content.get_child(0) as Control).get_combined_minimum_size().y - least if _narrow \
		else _main.get_combined_minimum_size().y - least
	var room := size.y - margins - taken
	# The coach's card, with the room it keeps for his words, may go on further
	# down: that does not make the ride's side any less whole.
	var beside := _aside.get_combined_minimum_size().y
	if _look:
		beside -= _look.get_combined_minimum_size().y + (_aside as BoxContainer).get_theme_constant("separation")
	var fits := room >= CHART_LEAST and (_narrow or beside + margins <= size.y)
	_plot.custom_minimum_size.y = floorf(minf(room, CHART_FULL)) if fits else CHART_SCROLLING


## Sends what is typed and not yet sent, before the page goes.
func give() -> void:
	if _rating:
		_rating.give()


func _left(end: Dictionary, ride: Dictionary, low: bool) -> Control:
	var box := UI.vbox(10 if low else 18, [_head(end, ride)])
	_troubles(box, end)
	if ride.get("race") is Dictionary:
		box.add_child(RaceCard.card(ride.race, SessionPopover.world_of(ride)))
	# The figures, the chart and the efforts are drawn as in the calendar's pop-up.
	var parts := SessionPopover.new(ride)
	box.add_child(parts._figures(ride))
	var chart: Control = parts._chart(ride)
	if chart:
		_plot = chart.get_child(0)
		_plot.custom_minimum_size.y = CHART_LEAST if low else CHART_FULL
		# The span of the time axis, in the core's words.
		var series: Dictionary = ride.series
		((chart.get_child(1) as Control).get_child(1) as Label).text = Format.text(series, "time_legend_text")
		box.add_child(chart)
	_under_chart(box, chart, ride, low)
	var efforts: Control = parts._efforts(ride.get("efforts", []))
	if efforts:
		box.add_child(efforts)
	if not ride.get("unplanned_efforts", []).is_empty():
		box.add_child(parts._unplanned(ride.unplanned_efforts))
	parts.free()
	box.add_child(_ways(ride, low))
	return box


## For a page that shows more of the ride: `chart` is the one just added, or
## null if the ride has none.
func _under_chart(_box: Control, _chart: Control, _ride: Dictionary, _low: bool) -> void:
	pass


## What ride it was, and what it was for.
func _head(end: Dictionary, ride: Dictionary) -> Control:
	# Drawn as a small heading, the core's words left as they are.
	var kind := UI.label(Format.text(end, "title"), "Caps")
	kind.uppercase = true
	var head := UI.vbox(2, [kind, UI.paragraph(str(ride.title), "H1", 1.2),
		UI.paragraph(str(ride.facts_text), "Muted")])
	var planned: Variant = ride.get("planned")
	if planned is Dictionary:
		var against := UI.paragraph(Format.text(planned, "text"), "Muted")
		against.name = "Planned"
		head.add_child(against)
	var tested := Format.text(ride, "test_text")
	if tested:
		head.add_child(UI.paragraph(tested, "Muted"))
	return head


## What went wrong on the way, under the head.
func _troubles(box: Control, end: Dictionary) -> void:
	var held := Format.text(end, "trainer_warning")
	if held:
		var warning := UI.paragraph(held, "")
		warning.add_theme_color_override("font_color", Tokens.c("bad_text"))
		box.add_child(warning)
	for problem in end.get("problems", []):
		box.add_child(UI.paragraph(str(problem), ""))


## Where one can go from the ride.
func _ways(ride: Dictionary, low: bool) -> Control:
	var ways := UI.flow(10)
	ways.name = "Ways"
	var page := Format.text(ride, "upload_page")
	var open := UI.button("Open in intervals.icu", "", func() -> void: OS.shell_open(page))
	open.disabled = page.is_empty()
	if page.is_empty():
		open.tooltip_text = "This ride is not on intervals.icu."
	open.set_meta("focus_key", "ride page")
	ways.add_child(open)
	if not CoachLookCard.asks(ride):
		var coach := UI.button("Ask the coach about this ride", "", func() -> void: coach_wanted.emit())
		coach.set_meta("focus_key", "ride coach")
		ways.add_child(coach)
	for button: Control in ways.get_children():
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	if _asks_below and ride.get("publication_question") is Dictionary:
		# In one line with them, so that the page fits a low window.
		ways.add_child(_publication(ride.publication_question, true))
	return ways


func _right(end: Dictionary, ride: Dictionary, proposals: Array, has_fit: bool, low: bool) -> Control:
	var box := UI.vbox(10 if low else 12)
	var look := CoachLookCard.card(ride, func(command: Dictionary) -> void: coach_command.emit(command))
	if look:
		_look = look
		box.add_child(look)
	var rating := RideRating.new(ride)
	if rating.is_empty():
		rating.free()
	else:
		_rating = rating
		rating.command_wanted.connect(func(command: Variant) -> void: command_wanted.emit(command))
		box.add_child(rating)
	for proposal: Dictionary in proposals:
		var card := ProposalPanel.new(proposal, "profile")
		card.answered.connect(func(id: String, accept: bool) -> void: proposal_answered.emit(id, accept))
		box.add_child(card)
	if not _asks_below and ride.get("publication_question") is Dictionary:
		box.add_child(UI.panel("Card", _publication(ride.publication_question)))
	if has_fit:
		box.add_child(UI.label("The FIT file has been made.", ""))
	else:
		for offer: Dictionary in end.get("offers", []):
			if offer.action == CoreTypes.Action.MAKE_FILE:
				var id := str(end.ride)
				var make := UI.button(str(offer.label), "", func() -> void: fit_wanted.emit(id))
				make.set_meta("focus_key", "make file")
				box.add_child(make)
	box.add_child(UI.paragraph(Format.text(ride, "saved_text"), "SmallMuted"))
	if UploadLine.says_something(ride):
		var upload := UploadLine.new(ride)
		upload.answered.connect(func(id: String, send: bool) -> void: upload_answered.emit(id, send))
		box.add_child(upload)
	var button := UI.button("Done", "Primary", func() -> void: done.emit(), Tokens.TARGET if low else Tokens.TARGET_LARGE)
	button.set_meta("focus_key", "done")
	button.ready.connect(func() -> void: button.grab_focus(true))
	var foot := StickyFoot.new(button)
	foot.name = "Foot"
	box.add_child(foot)
	return box


## What the core asks about Strava, in its words. "No" is marked as chosen
## already, and can still be said: that ends the question. `in_a_line` puts the
## words and the buttons side by side.
func _publication(question: Dictionary, in_a_line := false) -> Control:
	var buttons := UI.hbox(10)
	var words := UI.label(str(question.text))
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var box := UI.vbox(8, [UI.hbox(10, [words, buttons])] if in_a_line else [words, buttons])
	box.name = "Publish"
	for offer: Dictionary in question.offers:
		var button := UI.button(str(offer.label), "NavCurrent" if offer.is_chosen else "",
			func() -> void: command_wanted.emit(offer.command))
		button.disabled = offer.refused_text != null
		button.set_meta("focus_key", "strava " + str(offer.action))
		buttons.add_child(button)
	for offer: Dictionary in question.offers:
		for said: Variant in [offer.about_text, offer.refused_text]:
			if said != null:
				box.add_child(UI.paragraph(str(said), "SmallMuted", 1.4))
	return box
