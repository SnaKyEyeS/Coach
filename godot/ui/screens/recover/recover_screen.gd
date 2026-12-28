extends Screen
## A ride a crash or a power cut interrupted, found at launch: what can be done
## with it is the core's offers. It takes the place of the home page and the calendar until that is
## decided. Reads the `launch` area.

## Which offers are being asked about once more (see `OfferBar`).
var _asking := {}


func watched() -> Array[String]:
	return ["launch"]


## The card is as wide as its words ask, or as the window allows.
func layout_key() -> String:
	return "%d" % int(_width())


## Of the window, not of this page: a card wider than the window would hold the
## page at its own width for good.
func _width() -> float:
	return minf(Tokens.PAGE.narrow, get_viewport_rect().size.x - 48.0)


func page_width() -> String:
	return "narrow"


func compose() -> Control:
	var unfinished: Array = core.object("launch").get("unfinished", [])
	if unfinished.is_empty():
		return Control.new()
	var ride: Dictionary = unfinished[0]
	var title := UI.paragraph("Your last ride did not finish", "H2", 1.2)
	var why := UI.paragraph("It was not brought to its end: the app or the computer stopped, or the ride could not be saved. What had been recorded up to then is safe.", "", 1.5)
	why.add_theme_font_size_override("font_size", 14)
	var name_label := UI.paragraph(str(ride.title), "Title", 1.3)
	# Everything has to show in a 1280 by 720 window without a scroll.
	var box := UI.vbox(10, [UI.vbox(6, [title, why]),
		UI.vbox(4, [name_label, UI.paragraph(str(ride.when), "Muted")]), _figures(ride)])
	if not ride.get("strip", []).is_empty():
		box.add_child(UI.vbox(4, [Recorded.new(ride.strip, float(ride.reached)),
			UI.label("Coloured: recorded · dark: not ridden or not recorded", "SmallMuted")]))
	var offers := CoreTypes.UnfinishedRide.new(ride).offers
	# The ways of carrying on each with what happens then; the other two side by side.
	var ways: Array[CoreTypes.Offer] = []
	var others: Array[CoreTypes.Offer] = []
	for offer in offers:
		if offer.action == CoreTypes.Action.GO_ON:
			ways.append(offer)
		else:
			others.append(offer)
	var live := shell.is_ready_for_commands()
	box.add_child(UI.vbox(10, [OfferBar.new(ways, core, "", _asking, live).stacked(Tokens.TARGET),
		OfferBar.new(others, core, "", _asking, live).in_a_line()]))
	box.add_child(UI.paragraph("A saved ride goes to the calendar like any other.", "SmallMuted", 1.45))
	if unfinished.size() > 1:
		box.add_child(UI.label("%d more interrupted after this one." % (unfinished.size() - 1), "SmallMuted"))
	var panel := UI.panel("Modal", UI.margin(box, 16, 0))
	panel.custom_minimum_size.x = _width()
	var centre := CenterContainer.new()
	centre.add_child(panel)
	centre.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	centre.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var scroll := UI.scroll(UI.margin(centre, 24, 4))
	scroll.set_meta("scroll_key", "page")
	return scroll


func _figures(ride: Dictionary) -> Control:
	var cells := [["Recorded", Format.span(ride.get("ridden")),
		Format.text(ride, "planned_text")]]
	if ride.get("distance_text") != null:
		cells.append(["Distance", str(ride.distance_text), ""])
	if ride.get("average_power_text") != null:
		cells.append(["Average power", str(ride.average_power_text), ""])
	var efforts := Format.text(ride, "efforts_text")
	if efforts:
		cells.append(["Efforts", efforts, ""])
	var row := UI.hbox(12)
	for cell in cells:
		var value := UI.label(cell[1], "Title")
		value.add_theme_font_override("font", Fonts.face("light"))
		value.add_theme_font_size_override("font_size", 26)
		var column := UI.vbox(2, [UI.label(cell[0], "TinyMuted"), value])
		if cell[2]:
			column.add_child(UI.label(cell[2], "TinyMuted"))
		row.add_child(UI.expand(column))
	return row


## The workout's profile, coloured as far as the recording reaches.
class Recorded extends Control:
	var _blocks: Array
	var _reached: float

	func _init(blocks: Array, reached: float) -> void:
		_blocks = blocks
		_reached = clampf(reached, 0.0, 1.0)
		custom_minimum_size = Vector2(40, 40)
		resized.connect(queue_redraw)

	func _draw() -> void:
		var dark: Array = []
		var done: Array = []
		for block in _blocks:
			var left := float(block.left)
			var right := float(block.right)
			if right <= _reached:
				done.append(block)
			elif left >= _reached:
				dark.append(block)
			else:
				var at := inverse_lerp(left, right, _reached)
				var height := lerpf(float(block.left_height), float(block.right_height), at)
				var first: Dictionary = block.duplicate()
				first.merge({"right": _reached, "right_height": height}, true)
				done.append(first)
				var rest: Dictionary = block.duplicate()
				rest.merge({"left": _reached, "left_height": height}, true)
				dark.append(rest)
		var rect := Rect2(Vector2.ZERO, size)
		Draw.blocks(self, rect, done, 2.0, 2.0)
		# The same shapes in one dull colour: a position past the end dims all.
		for block in dark:
			Draw.blocks(self, rect, [block.merged({"zone": 0}, true)], 2.0, 2.0)
