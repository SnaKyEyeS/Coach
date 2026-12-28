class_name FieldsPanel
extends VBoxContainer
## The fields of the chosen step or repeat, as the core describes them: every
## number with the limits of its buttons, what is wrong said under its field.

## A command to send as it is.
signal wanted(command: Variant)

const LABEL_WIDE := 62

var _core: CoreProxy
var _shown: Variant = null
var _enabled := true


func _init(core: CoreProxy) -> void:
	_core = core
	add_theme_constant_override("separation", 6)


## The command that makes a change to the draft.
static func command(change: Variant) -> Dictionary:
	return {"change_workout_draft": {"change": change}}


## Makes the fields anew if they say something else than before.
func show_chosen(chosen: CoreTypes.Chosen, enabled: bool) -> void:
	var said: Variant = chosen.raw.duplicate(true) if chosen else {}
	if typeof(said) == typeof(_shown) and said == _shown and enabled == _enabled:
		return
	_shown = said
	_enabled = enabled
	var held := KeptFocus.hold(self)
	UI.clear(self)
	_compose(chosen)
	KeptFocus.give_back(self, held)


func _compose(chosen: CoreTypes.Chosen) -> void:
	if not chosen:
		add_child(UI.label("A step's fields show here.", "SmallMuted"))
		return
	var title := UI.hbox(10, [UI.label(chosen.title_text, "Subtitle")])
	if chosen.about_text != null:
		var about := UI.label(str(chosen.about_text), "SmallMuted")
		about.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		title.add_child(about)
	add_child(title)
	if chosen.step:
		_step(chosen.id, chosen.step)
	if chosen.repeat:
		var times := chosen.repeat.times
		add_child(_row("Times", [_number("Times", "times %d" % chosen.id, times,
			func(to: float) -> Variant: return {"times": {"id": chosen.id, "times": int(to)}})]))
		_problem(chosen.repeat.problem_text)
	var offers := UI.hbox(8, [UI.spacer()])
	for offer in chosen.offers:
		var button := UI.button(offer.label, "Quiet", func() -> void: wanted.emit(offer.command), 28)
		button.set_meta("focus_key", "chosen " + offer.action)
		button.disabled = not _enabled or offer.refused_text != null
		if offer.action == CoreTypes.Action.REMOVE:
			button.add_theme_color_override("font_color", Tokens.c("bad_text"))
		offers.add_child(button)
	add_child(offers)


func _step(id: int, step: CoreTypes.StepFields) -> void:
	var change := func(what: Variant) -> Variant: return {"step": {"id": id, "change": what}}
	var length := _row("Length", [
		_number("Minutes", "minutes %d" % id, step.minutes,
			func(to: float) -> Variant: return change.call({"minutes": to})),
		_number("Seconds", "seconds %d" % id, step.seconds,
			func(to: float) -> Variant: return change.call({"seconds": to})),
	])
	add_child(length)
	_mark_wrong(length, step.length_problem_text)
	_problem(step.length_problem_text)
	add_child(_row("Target", [_choice("kind", step.kinds)]))
	if not step.values.is_empty():
		var parts: Array = []
		for index in step.values.size():
			var number: CoreTypes.Number = step.values[index]
			if index > 0:
				parts.append(_dash())
			var unit := number.unit if index == step.values.size() - 1 else ""
			parts.append(_number("Target %d" % (index + 1), "value %d %d" % [id, index], number,
				func(to: float) -> Variant: return change.call({"value": {"index": index, "value": to}}), unit))
		parts.append(_choice("unit", step.units))
		var values := _row("", parts)
		add_child(values)
		_mark_wrong(values, step.target_problem_text)
	if step.other_text != null:
		add_child(_row("", [UI.label(str(step.other_text), "SmallMuted")]))
	_problem(step.target_problem_text)
	var cadence: Array = []
	for index in step.cadence.size():
		var number: CoreTypes.Number = step.cadence[index]
		if index > 0:
			cadence.append(_dash())
		cadence.append(_number("Cadence %d" % (index + 1), "cadence %d %d" % [id, index], number,
			func(to: float) -> Variant: return change.call({"cadence": {"index": index, "rpm": to}}),
			number.unit if index == step.cadence.size() - 1 else ""))
	var offer := step.cadence_offer
	var removes := not step.cadence.is_empty()
	var toggle := UI.button("×" if removes else offer.label, "Quiet" if removes else "Link",
		func() -> void: wanted.emit(offer.command), 30)
	toggle.accessibility_name = offer.label
	toggle.tooltip_text = offer.label if removes else ""
	toggle.set_meta("focus_key", "cadence %d" % id)
	toggle.disabled = not _enabled
	cadence.append(toggle)
	add_child(_row("Cadence", cadence))
	_problem(step.cadence_problem_text)
	var cue := TextField.new("", step.cue, "cue %d" % id)
	(cue.get_child(0) as CanvasItem).visible = false
	cue.edit.placeholder_text = "what you read while riding it"
	cue.edit.custom_minimum_size.y = 34
	cue.edit.editable = _enabled
	cue.name = "Cue"
	cue.committed.connect(func(text: String) -> void: wanted.emit(command(change.call({"cue": text}))))
	add_child(_row("Cue", [UI.expand(cue)]))
	_problem(step.cue_problem_text)


func _row(label: String, parts: Array) -> HBoxContainer:
	var name_of := UI.label(label, "SmallMuted")
	name_of.custom_minimum_size.x = LABEL_WIDE
	name_of.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.hbox(8, [name_of] + parts)
	row.name = (label if label else "Values") + "Row"
	return row


static func _dash() -> Label:
	var dash := UI.label("–", "Muted")
	dash.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return dash


func _problem(text: Variant) -> void:
	if text == null:
		return
	var why := UI.paragraph(str(text), "SmallMuted", 1.35)
	why.add_theme_color_override("font_color", Tokens.c("warning"))
	add_child(_row("", [why]))


## The numbers of a row that is wrong are coloured as its sentence is.
func _mark_wrong(row: Control, problem: Variant) -> void:
	if problem == null:
		return
	for stepper in row.find_children("*", "HBoxContainer", true, false):
		if stepper is Stepper and (stepper as Stepper).field:
			(stepper as Stepper).field.edit.add_theme_color_override("font_color", Tokens.c("warning"))


## A number with its buttons; `change` gives the change that sets it.
func _number(name_of: String, key: String, number: CoreTypes.Number, change: Callable, unit := "?") -> Stepper:
	var shown := number.value_text
	var stepper := Stepper.new(name_of, shown, key, number.unit if unit == "?" else unit)
	stepper.name = name_of
	var core := _core
	stepper.count(core, key, number.value, number.min, number.max, number.by,
		func(to: float) -> Signal: return core.send(command(change.call(to))), _enabled)
	stepper.field.edit.editable = _enabled
	stepper.committed.connect(func(text: String) -> void:
		var typed := text.replace(",", ".")
		if typed.is_valid_float():
			wanted.emit(command(change.call(typed.to_float())))
		else:
			stepper.field.take_back(shown))
	return stepper


## One of a few, as the core offers them.
func _choice(what: String, offers: Array[CoreTypes.Offer]) -> Segmented:
	var options: Array = []
	var current := ""
	for index in offers.size():
		options.append([str(index), offers[index].label])
		if offers[index].is_chosen:
			current = str(index)
	var choice := Segmented.new(options, current, 32)
	choice.name = what
	choice.chosen.connect(func(value: String) -> void:
		var offer: CoreTypes.Offer = offers[int(value)]
		if not offer.is_chosen:
			wanted.emit(offer.command))
	for button: Button in choice.find_children("*", "Button", true, false):
		var offer: CoreTypes.Offer = offers[int(str(button.get_meta("value")))]
		button.set_meta("focus_key", "%s %s" % [what, button.get_meta("value")])
		button.disabled = not _enabled or offer.refused_text != null
		button.tooltip_text = "" if offer.refused_text == null else str(offer.refused_text)
	return choice
