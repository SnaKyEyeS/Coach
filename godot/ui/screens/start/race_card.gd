extends PanelContainer
## The card of the Race page: laps, riders, how strong they are and how they
## race, and the way to them one by one. All of it in the core's words and
## offers (`race_setup`). On a road that cannot be read there are no laps: what
## the core says of it stands in their place.

## The row "Riders and attacks" was pressed.
signal riders_wanted
## A question was asked or settled: the page is to be made anew.
signal asked
## A command to send, as it is.
signal command_wanted(command: Variant)

## The height of its controls: a race's column has to fit the window.
const HIGH := 32

var _enabled := false
## The offer that waits for a yes, kept by the screen across rebuilds:
## {about: "level" or "temper", offer: its dictionary, fresh}.
var _asking: Dictionary


func _init(race: CoreTypes.RaceSetup, ready_for_commands: bool, asking: Dictionary) -> void:
	_enabled = ready_for_commands
	_asking = asking
	name = "Race"
	theme_type_variation = "Card"
	var rows: Array = [UI.caps("Race")]
	var problem: Label = null
	if race.problem_text != null:
		problem = UI.paragraph(str(race.problem_text), "", 1.4)
		problem.name = "Problem"
		problem.add_theme_color_override("font_color", Tokens.c("warning"))
	if race.laps != null:
		rows.append(_laps(race))
	elif problem != null:
		rows.append(problem)
	rows.append(_count("Riders", race.bot_count, "riders",
		func(count: int) -> void: command_wanted.emit({"set_race_bots": {"count": count}})))
	rows.append(_choice("Level", "level", race.levels))
	rows.append(_choice("Racing", "temper", race.tempers))
	rows.append(_riders(race))
	# With laps to choose, what else is wrong with the race stands last.
	if race.laps != null and problem != null:
		rows.append(problem)
	add_child(UI.vbox(10, rows))


func _row(name_of: String, control: Control) -> Control:
	var label := UI.label(name_of)
	UI.expand(label)
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(12, [label, control])
	return row


func _laps(race: CoreTypes.RaceSetup) -> Control:
	if not race.is_loop:
		var words := UI.label(race.laps.value_text, "Muted")
		words.custom_minimum_size.y = Stepper.HEIGHT + 2
		words.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		return _row("Laps", words)
	return _count("Laps", race.laps, "laps", func(laps: int) -> void: command_wanted.emit({"set_race_laps": {"laps": laps}}))


func _count(name_of: String, amount: CoreTypes.Amount, key: String, send: Callable) -> Control:
	var value := amount.value
	var stepper := Stepper.new(key, str(value), key, "", false)
	stepper.name = name_of
	stepper.less.disabled = not _enabled or value <= amount.min
	stepper.more.disabled = not _enabled or value >= amount.max
	stepper.stepped.connect(func(direction: int) -> void: send.call(value + direction))
	return _row(name_of, stepper)


## One of the levels or tempers, or the question its choice asks first.
func _choice(name_of: String, about: String, offers: Array[CoreTypes.Offer]) -> Control:
	if _asking.get("about", "") == about:
		return _question(name_of)
	var options: Array = []
	var chosen := ""
	for i in offers.size():
		options.append([str(i), offers[i].label])
		if offers[i].is_chosen:
			chosen = str(i)
	var segments := Segmented.new(options, chosen, HIGH)
	segments.name = name_of
	var buttons := segments.find_children("*", "Button", true, false)
	for i in buttons.size():
		var button := buttons[i] as Button
		button.disabled = not _enabled or offers[i].refused_text != null
		var told: Variant = offers[i].refused_text if offers[i].refused_text != null else offers[i].about_text
		button.tooltip_text = "" if told == null else str(told)
	segments.chosen.connect(func(value: String) -> void:
		var offer := offers[int(value)]
		if offer.is_chosen:
			return
		if offer.confirm_text == null:
			command_wanted.emit(offer.command)
			return
		_asking.merge({"about": about, "label": offer.label, "words": str(offer.confirm_text),
			"command": offer.command, "fresh": true}, true)
		asked.emit())
	return _row(name_of, segments)


func _question(name_of: String) -> Control:
	var command: Variant = _asking.command
	var yes := UI.button("Yes, %s" % str(_asking.label).to_lower(), "Primary", func() -> void:
		_asking.clear()
		command_wanted.emit(command)
		asked.emit(), 36)
	yes.set_meta("focus_key", "yes")
	var no := UI.button("Cancel", "", func() -> void:
		_asking.clear()
		asked.emit(), 36)
	no.set_meta("focus_key", "no")
	# The keyboard goes there when the question first appears.
	if _asking.erase("fresh"):
		no.ready.connect(no.grab_focus, CONNECT_DEFERRED)
	var box := UI.vbox(8, [UI.label(name_of), UI.paragraph(str(_asking.words), "SmallMuted", 1.4),
		UI.flow(8, [yes, no])])
	box.name = "Question"
	return box


func _riders(race: CoreTypes.RaceSetup) -> Button:
	var count := UI.label(Format.text(race.raw, "attack_count_text"), "SmallMuted")
	UI.expand(count)
	count.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	var line := UI.hbox(10, [UI.label("Riders and attacks"), count, UI.label("›", "Muted")])
	var inside := UI.margin(line, 12, 0)
	inside.set_anchors_preset(Control.PRESET_FULL_RECT)
	WorldPicker._let_through(inside)
	var row := UI.button("", "Choice", func() -> void: riders_wanted.emit(), 38)
	row.name = "Riders and attacks"
	row.set_meta("focus_key", "riders")
	row.disabled = not _enabled
	row.add_child(inside)
	return row
