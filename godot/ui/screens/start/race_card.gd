extends PanelContainer
## The card of the Race page: laps, the neutral start, riders, how strong they
## are and how they race, and the way to them one by one. All of it in the core's words and
## offers (`race_setup`). On a road that cannot be read there are no laps: what
## the core says of it stands in their place.

## The row "Riders and attacks" was pressed.
signal riders_wanted
## A question was asked or settled: the page is to be made anew.
signal asked
## A command to send, as it is.
signal command_wanted(command: Variant)

const OfferSegments := preload("res://ui/screens/start/offer_segments.gd")

## The height of its controls: a race's column has to fit the window.
const HIGH := 32
## Under what the question that is over is kept, so that what asked it gets the
## keyboard back.
const BACK := "back_to"

var _core: CoreProxy
var _enabled := false
## The offer that waits for a yes, kept by the screen across rebuilds:
## {about: "level" or "temper", offer: its dictionary, fresh}.
var _asking: Dictionary


## `said` are the sentences the column shows already, and this card does not
## repeat.
func _init(race: CoreTypes.RaceSetup, core: CoreProxy, ready_for_commands: bool, asking: Dictionary,
		said: Array) -> void:
	_core = core
	_enabled = ready_for_commands
	_asking = asking
	name = "Race"
	theme_type_variation = "Card"
	var rows: Array = [UI.caps("Race")]
	var problem: Label = null
	if race.problem_text != null and not race.problem_text in said:
		problem = UI.paragraph(str(race.problem_text), "", 1.4)
		problem.name = "Problem"
		problem.add_theme_color_override("font_color", Tokens.c("warning"))
	if race.laps != null:
		rows.append(_laps(race))
	elif problem != null:
		rows.append(problem)
	rows.append_array(_roll_out(race))
	rows.append(_count("Riders", race.bot_count, "riders",
		"set_race_bots", "count"))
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
	return _count("Laps", race.laps, "laps", "set_race_laps", "laps")


func _count(name_of: String, amount: CoreTypes.Amount, key: String, command: String,
		argument: String) -> Control:
	var stepper := Stepper.new(key, str(amount.value), key, "", false)
	stepper.name = name_of
	var core := _core
	stepper.count(core, key, amount.value, amount.min, amount.max, 1.0, func(to: float) -> Signal:
		return core.send({command: {argument: int(to)}}), _enabled)
	return _row(name_of, stepper)


## How long the neutral start is, in a list of the core's offers. What the core
## says of it is told when pointed at, and in a line of its own where this road
## cannot hold it before the start: it is then taken from the road, or there is
## none although one is chosen.
func _roll_out(race: CoreTypes.RaceSetup) -> Array:
	var roll_out := race.roll_out
	var offers := roll_out.lengths
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(120, HIGH)
	list.set_meta("focus_key", "roll_out")
	list.disabled = not _enabled
	list.tooltip_text = roll_out.about_text
	var chosen := ""
	for i in offers.size():
		list.add_item(offers[i].label)
		list.set_item_disabled(i, offers[i].refused_text != null)
		if offers[i].is_chosen:
			list.select(i)
			chosen = offers[i].label
	list.item_selected.connect(func(index: int) -> void:
		if not offers[index].is_chosen:
			command_wanted.emit(offers[index].command))
	var row := _row("Neutral start", list)
	row.name = "Neutral start"
	var taken_from_the_road: bool = roll_out.start_m != null and float(roll_out.start_m) > 0.0
	if not taken_from_the_road and chosen == roll_out.length_text:
		return [row]
	var about := UI.paragraph(roll_out.about_text, "SmallMuted", 1.4)
	about.name = "Neutral start about"
	return [row, about]


## One of the levels or tempers, or the question its choice asks first. After
## the question the keyboard goes back to what was pressed.
func _choice(name_of: String, about: String, offers: Array[CoreTypes.Offer]) -> Control:
	if _asking.get("about", "") == about:
		return _question(name_of)
	var segments := OfferSegments.make(offers, HIGH, func(offer: CoreTypes.Offer) -> void:
		if offer.confirm_text == null:
			command_wanted.emit(offer.command)
			return
		var pressed := get_viewport().gui_get_focus_owner()
		_asking.clear()
		_asking.merge({"about": about, "label": offer.label, "words": str(offer.confirm_text),
			"command": offer.command, "fresh": true, "hidden": pressed != null and not pressed.has_focus(true)}, true)
		asked.emit(), _enabled)
	segments.name = name_of
	if _asking.get(BACK, "") == about:
		var hidden: bool = _asking.hidden
		for button: Button in segments.find_children("*", "Button", true, false):
			if button.text == _asking.label:
				button.ready.connect(button.grab_focus.bind(hidden), CONNECT_DEFERRED)
		_asking.clear()
	return _row(name_of, segments)


func _question(name_of: String) -> Control:
	var command: Variant = _asking.command
	var yes := UI.button("Yes, %s" % str(_asking.label).to_lower(), "Primary", func() -> void:
		take_back(_asking)
		command_wanted.emit(command)
		asked.emit(), 36)
	yes.set_meta("focus_key", "yes")
	var no := UI.button("Cancel", "", func() -> void:
		take_back(_asking)
		asked.emit(), 36)
	no.set_meta("focus_key", "no")
	# The keyboard goes there when the question first appears.
	if _asking.erase("fresh"):
		no.ready.connect(no.grab_focus, CONNECT_DEFERRED)
	var box := UI.vbox(8, [UI.label(name_of), UI.paragraph(str(_asking.words), "SmallMuted", 1.4),
		UI.flow(8, [yes, no])])
	box.name = "Question"
	return box


## Whether a question is asked.
static func is_asking(asking: Dictionary) -> bool:
	return asking.has("about")


## The question is over: the card that is made next focuses what asked it.
static func take_back(asking: Dictionary) -> void:
	asking[BACK] = asking["about"]
	asking.erase("about")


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
