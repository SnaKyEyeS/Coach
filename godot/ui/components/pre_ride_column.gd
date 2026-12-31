class_name PreRideColumn
extends VBoxContainer
## The right-hand column of a page before a ride: the devices, a card of the
## page's own if it has one, the options and Start. `preparation` is the content
## of that area, `route` that of `chosen_route`'s `route` or null.

## "Change" beside the devices.
signal devices_wanted
## "Start": the shell starts it, building its world first.
signal start_wanted(is_race: bool)
## "Set your FTP", under what asks for it.
signal rider_wanted
## A row of the options was pressed: the picker that opens.
signal picker_wanted(kind: GDScript)

var _core: CoreProxy
var _ready_for_commands := false
var _start: Control


func _init(preparation: Dictionary, route: Variant, core: CoreProxy, ready_for_commands: bool,
		own: Control = null) -> void:
	_core = core
	_ready_for_commands = ready_for_commands
	add_theme_constant_override("separation", 12)
	var devices := _devices(preparation)
	# The cards of one column have one padding; a race's are the closer ones.
	if is_race(preparation):
		devices.theme_type_variation = "Card"
	add_child(devices)
	if own:
		add_child(own)
	add_child(_options(preparation, route))
	_start = _begin(preparation)
	add_child(_start)


## A ride without targets, along whatever road: the core says which page it has.
static func is_free(preparation: Dictionary) -> bool:
	var ride: Variant = preparation.get("ride")
	return ride != null and Format.text(ride, "page") == CoreTypes.RidePage.FREE


## A race against simulated riders.
static func is_race(preparation: Dictionary) -> bool:
	var ride: Variant = preparation.get("ride")
	return ride != null and Format.text(ride, "page") == CoreTypes.RidePage.RACE


## In a short window Start comes first, so that it is never out of sight.
func start_first(first := true) -> void:
	move_child(_start, 0 if first else get_child_count() - 1)


## A line for each device; one that is not ready says why under it.
func _devices(preparation: Dictionary) -> Control:
	var change := UI.button("Change", "Link", func() -> void: devices_wanted.emit(), 24)
	change.name = "Change"
	change.set_meta("focus_key", "change devices")
	var head := UI.caps("Devices")
	head.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	# The button is higher than the heading: it reaches into the room around the
	# line, so that the heading stands where the other cards' do.
	var link := UI.margin(change, 0, -5)
	var rows := UI.vbox(10, [UI.hbox(10, [UI.expand(head), link])])
	for entry: Dictionary in preparation.get("devices", []):
		var name_text := str(entry.role_text)
		if entry.get("device"):
			name_text += " · " + entry.device
		var name_label := UI.paragraph(name_text, "", 1.3)
		name_label.add_theme_font_override("font", Fonts.face("medium"))
		var connection: Variant = entry.get("connection") if _ready_for_commands else null
		var state := UI.label(Format.text(entry, "readiness_text") if _ready_for_commands else "", "SmallMuted")
		if connection == "connected":
			state.add_theme_color_override("font_color", Tokens.c("good"))
		var words := UI.vbox(3, [name_label])
		if connection != "connected":
			words.add_child(UI.paragraph(str(entry.text), "SmallMuted", 1.3))
		# Said only when the battery is getting low: in the place of "Ready", or
		# under the sentence of one that is not.
		var low := Format.text(entry, "battery_low_text") if _ready_for_commands else ""
		if low:
			var battery := state
			if connection != "connected":
				battery = UI.paragraph(low, "SmallMuted", 1.3)
				words.add_child(battery)
			battery.text = low
			battery.add_theme_color_override("font_color", Tokens.c("warning"))
		var row := UI.hbox(10, [DeviceStatus.dot_of(connection, 10), UI.expand(words), state])
		# What a ready one does is still to be read.
		row.tooltip_text = str(entry.text)
		row.mouse_filter = Control.MOUSE_FILTER_PASS
		rows.add_child(row)
	return UI.panel("CardRoomy", rows)


func _options(preparation: Dictionary, route: Variant) -> Control:
	var sources: Array = []
	var chosen := ""
	for one: Dictionary in preparation.get("power_offers", []):
		var source := str(one.command.choose_power_source.source)
		sources.append([source, str(one.label)])
		if one.is_chosen:
			chosen = source
	# A race's column is the longer one, with its card: its options stand closer.
	var race := is_race(preparation)
	var power := Segmented.new(sources, chosen, 34 if race else 42)
	power.chosen.connect(func(value: String) -> void: _core.act("choose_power_source", {"source": value}))
	var rows: Array = [_option("Power measured by", power)]
	if Format.text(preparation, "stand_in_text"):
		var stand_in := UI.paragraph(Format.text(preparation, "stand_in_text"), "SmallMuted", 1.4)
		stand_in.name = "StandIn"
		rows.append(stand_in)
	# Intensity means nothing in a race.
	if not race:
		var percent := int(preparation.intensity_percent)
		var intensity := Stepper.new("intensity", str(percent), "intensity", "%", false)
		var core := _core
		# The core holds it within its limits, which it does not tell.
		intensity.count(core, "intensity", percent, 0.0, INF, 1.0, func(to: float) -> Signal:
			return core.send({"choose_intensity": {"percent": int(to)}}), _ready_for_commands)
		intensity.less.disabled = false
		intensity.more.disabled = false
		rows.append(_option("Intensity", intensity))
	# How the trainer rides a session; a free ride's or a race's page says what it is.
	var ride: Variant = preparation.get("ride")
	if not is_free(preparation) and not race:
		rows.push_front(_mode(Format.DASH if ride == null
			else Format.text(ride, "kind_text", Format.DASH), preparation.get("test_page") is Dictionary))
	rows.append(_road(preparation, route))
	return UI.card("Options", rows, 10 if race else 14, "Card" if race else "CardRoomy")


func _option(name_of: String, control: Control) -> Control:
	var label := UI.label(name_of)
	UI.expand(label)
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(12, [label, control])
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return row


## What makes the ride hard: a sentence of the core, which wraps beside its name
## so that it never widens the column. On the page of the FTP tests two lines are
## kept for it, so that nothing under it moves when the other test is taken.
func _mode(words: String, keeps_two_lines: bool) -> Control:
	var value := UI.paragraph(words, "Muted", 1.3)
	value.name = "Mode"
	value.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	if keeps_two_lines:
		value.ready.connect(func() -> void:
			var high := value.get_theme_font("font").get_height(value.get_theme_font_size("font_size"))
			value.custom_minimum_size.y = 2.0 * high + value.get_theme_constant("line_spacing"))
	var label := UI.label("Mode")
	label.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return UI.hbox(12, [label, value])


## Where to ride: a row for the world and one for the route, each opens its
## picker. The words are the core's `chosen_place`.
func _road(preparation: Dictionary, route: Variant) -> Control:
	var place := CoreTypes.ChosenPlace.new(preparation.chosen_place)
	var facts := ""
	if route != null and route.preview != null:
		facts = "%s · %s ↑" % [route.preview.length_text, route.preview.ascent_text]
	return UI.vbox(8, [_place_row("world", "World", place.world_name, "", WorldPicker),
		_place_row("route", "Route", place.route_name, facts, RoutePicker)])


func _place_row(key: String, name_of: String, value: String, facts: String, picker: GDScript) -> Button:
	var chosen := UI.label(value, "")
	chosen.add_theme_font_override("font", Fonts.face("medium"))
	chosen.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	chosen.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	UI.expand(chosen)
	var line := UI.hbox(10, [UI.label(name_of), chosen])
	if facts:
		line.add_child(UI.label(facts, "SmallMuted"))
	line.add_child(UI.label("›", "Muted"))
	var inside := UI.margin(line, 12, 0)
	inside.set_anchors_preset(Control.PRESET_FULL_RECT)
	WorldPicker._let_through(inside)
	var row := UI.button("", "Choice", func() -> void: picker_wanted.emit(picker))
	row.set_meta("focus_key", key)
	row.disabled = not _ready_for_commands
	row.add_child(inside)
	return row


## What is missing or to be said, and Start.
func _begin(preparation: Dictionary) -> Control:
	var box := UI.vbox(10)
	for sentence in preparation.get("missing", []):
		var line := UI.paragraph(str(sentence), "", 1.45)
		line.add_theme_color_override("font_color", Tokens.c("warning"))
		box.add_child(line)
	for sentence in preparation.get("remarks", []):
		box.add_child(UI.paragraph(str(sentence), "", 1.45))
	if preparation.get("is_ftp_asked", false):
		var rider := UI.button("Set your FTP", "Link", func() -> void: rider_wanted.emit(), 24)
		rider.name = "SetFtp"
		rider.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		box.add_child(rider)
	if preparation.get("failure_text"):
		var failure := UI.paragraph(str(preparation.failure_text), "")
		failure.add_theme_color_override("font_color", Tokens.c("bad_text"))
		box.add_child(failure)
	var core := _core
	var offer: Variant = preparation.get("start_offer")
	# A race's button says what the core says, and why it cannot be pressed.
	var label := "Start"
	if is_race(preparation) and offer != null:
		label = str(offer.label)
		var reason: Variant = offer.refused_text
		# What is missing says it already: the reason may be all of that in one.
		if reason != null and preparation.get("missing", []).is_empty() and not reason in preparation.get("remarks", []):
			box.add_child(UI.paragraph(str(reason), "", 1.45))
	var start := UI.button(label, "Primary", func() -> void: start_wanted.emit(is_race(preparation)), Tokens.TARGET_MAIN)
	start.set_meta("focus_key", "Start")
	start.add_theme_font_size_override("font_size", 18)
	for state in ["normal", "hover", "pressed", "disabled"]:
		var fill := Tokens.c("accent" if state in ["normal", "disabled"] else "accent_hover")
		if state == "disabled":
			fill.a = 0.4
		start.add_theme_stylebox_override(state, ThemeBuilder.box(fill, Color.TRANSPARENT, 10))
	start.disabled = offer == null or offer.refused_text != null or not _ready_for_commands
	box.add_child(start)
	return box
