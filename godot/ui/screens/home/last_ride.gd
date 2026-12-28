extends VBoxContainer
## The latest ride: its figures, a small chart of it, and the ways to look at it
## and to ride it again. `headed` puts its day over the box, `head_high` being
## the height of the headings beside it.

signal open_wanted(id: String)
## "Ride it again" was pressed.
signal wanted(offer: CoreTypes.Offer)

const Parts := preload("res://ui/screens/home/home_parts.gd")
const RideTrace := preload("res://ui/components/ride_trace.gd")

const WIDTH := 290
## The least height of the chart; it takes what more there is.
const CHART := 42.0


func _init(last: CoreTypes.LastRide, headed: bool, head_high := 0.0) -> void:
	name = "Last ride"
	add_theme_constant_override("separation", 6)
	var head := UI.hbox(8, [UI.expand(UI.caps("Last ride")), UI.label(last.date_text, "SmallMuted")])
	head.custom_minimum_size.y = head_high
	var box := UI.vbox(5, [null if headed else head, Parts.line(last.title, "Subtitle"),
		_figures(last)])
	if last.trace != null or last.trace_is_coming:
		var chart := RideTrace.new(last.trace, CHART)
		box.add_child(UI.expand_down(chart))
	else:
		box.add_child(UI.expand_down(UI.spacer()))
	box.add_child(_buttons(last))
	var panel := UI.panel("HomeTile", box)
	if headed:
		add_child(head)
		custom_minimum_size.x = WIDTH
	add_child(UI.expand_down(panel))


func _figures(last: CoreTypes.LastRide) -> Control:
	var figures := UI.flow(10)
	var numbers := last.numbers
	for one: Array in [[numbers.duration.text if numbers.duration != null else null, ""],
			[numbers.distance_text, ""], [last.load_label, ""],
			[numbers.average_heart_rate_text, "heart"], [numbers.normalized_power_text, "power"]]:
		if one[0] == null:
			continue
		var figure := UI.label(str(one[0]), "Small")
		if one[1]:
			figure.add_theme_color_override("font_color", Tokens.c(one[1]))
		figures.add_child(figure)
	return figures


func _buttons(last: CoreTypes.LastRide) -> Control:
	var id := last.id
	var open := UI.button(last.open.label, "", func() -> void: open_wanted.emit(id))
	open.set_meta("focus_key", "last ride")
	var row := UI.hbox(8, [UI.expand(open)])
	var offer := last.again
	if offer != null:
		var again := Parts.offer_button(offer, func(pressed: CoreTypes.Offer) -> void:
			wanted.emit(pressed), "ride again")
		row.add_child(UI.expand(again))
	return row
