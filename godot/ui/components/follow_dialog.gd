class_name FollowDialog
extends VBoxContainer
## What following a plan would be, as the core says it (`preview_follow`, its
## answer `follow`): the Monday it starts on, the week it begins with, whether it
## ends on the goal, what goes on the calendar, and the offer that does it. Each
## choice is asked of the core again.

## It is over: followed, or given up.
signal done

const LABEL_WIDTH := 140
const LIST_WIDTH := 220

var _core: CoreProxy
var _ask: Variant
## The number of the question whose answer counts.
var _asked := 0
var _said: Dictionary = {}


## `ask` is the command that asks for the dialog, as an offer has it.
func _init(core: CoreProxy, ask: Variant) -> void:
	_core = core
	_ask = ask
	add_theme_constant_override("separation", 12)
	add_child(UI.label("Loading…", "Muted"))


func _ready() -> void:
	_send(_ask)


## The answer shown.
func answer() -> Dictionary:
	return _said


func _send(command: Variant) -> void:
	_asked += 1
	var mine := _asked
	var result: Dictionary = await _core.send(command)
	if mine != _asked or not is_inside_tree():
		return
	var said: Variant = result.get("answer")
	if result.get("ok", false) and said is Dictionary and said.has("follow"):
		_show(said.follow)
		return
	var failure: Dictionary = result.get("failure", {})
	var words := UI.paragraph(str(failure.get("message", "The plan cannot be followed.")), "", 1.45)
	var held := KeptFocus.hold(self)
	UI.clear(self)
	add_child(words)
	add_child(UI.hbox(8, [UI.spacer(), _cancel()]))
	KeptFocus.give_back(self, held)


## Asks again with what was chosen changed.
func _choose(change: Dictionary) -> void:
	var wish := {"id": str(_said.plan), "starts": str(_said.starts_date), "ends_on_goal": false,
		"from_week": _said.from_week}
	wish.merge(change, true)
	_send({"preview_follow": wish})


func _show(said: Dictionary) -> void:
	_said = said
	var held := KeptFocus.hold(self)
	UI.clear(self)
	add_child(UI.paragraph(str(said.title_text), "Title", 1.2))
	var mondays: Array = said.mondays
	add_child(_line("Starts on Monday", _list("follow starts", mondays, said.ends_on_goal,
		func(i: int) -> void: _choose({"starts": str(mondays[i].starts_date)}))))
	var weeks: Array = said.weeks
	add_child(_line("Begin at week", _list("follow week", weeks, said.ends_on_goal,
		func(i: int) -> void: _choose({"from_week": weeks[i].week}))))
	if said.end_on_goal_text != null:
		var box := CheckBox.new()
		box.name = "EndOnGoal"
		box.text = str(said.end_on_goal_text)
		box.button_pressed = said.ends_on_goal
		box.disabled = not said.can_end_on_goal
		box.set_meta("focus_key", "follow goal")
		box.toggled.connect(func(on: bool) -> void:
			if on:
				_choose({"starts": null, "from_week": null, "ends_on_goal": true})
			else:
				_choose({}))
		add_child(UI.margin(box, LABEL_WIDTH + 2, 0, 0, 0))
	var words := PackedStringArray()
	var past := Format.text(said, "past_goal_text")
	if past:
		var warns := UI.paragraph(past, "", 1.45)
		warns.name = "PastGoal"
		warns.add_theme_color_override("font_color", Tokens.c("warning"))
		add_child(warns)
	for key: String in ["goal_passed_text", "places_text", "left_out_text", "shared_days_text", "mirror_text"]:
		var one := Format.text(said, key)
		if one:
			words.append(one)
	var sentences := UI.paragraph(" ".join(words), "Soft", 1.45)
	sentences.name = "Sentences"
	add_child(sentences)
	var offer := CoreTypes.Offer.new(said.offer)
	if offer.refused_text != null:
		var refused := UI.paragraph(str(offer.refused_text), "", 1.45)
		refused.add_theme_color_override("font_color", Tokens.c("warning"))
		add_child(refused)
	var follow := UI.button(offer.label, "Primary", func() -> void:
		done.emit()
		_carry_out(_core, offer.command), Tokens.TARGET_LARGE)
	follow.disabled = offer.refused_text != null
	follow.set_meta("focus_key", "follow go")
	add_child(UI.hbox(8, [UI.spacer(), _cancel(), follow]))
	KeptFocus.give_back(self, held)


func _cancel() -> Button:
	var cancel := UI.button("Cancel", "", func() -> void: done.emit(), Tokens.TARGET_LARGE)
	cancel.set_meta("focus_key", "follow cancel")
	return cancel


func _line(words: String, control: Control) -> Control:
	var label := UI.label(words)
	label.custom_minimum_size.x = LABEL_WIDTH
	return UI.hbox(10, [label, control])


## A list of `choices` (each with a `label` and `is_chosen`); `picked` gets the
## place of the one chosen.
func _list(key: String, choices: Array, off: bool, picked: Callable) -> OptionButton:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.custom_minimum_size = Vector2(LIST_WIDTH, Tokens.TARGET)
	list.set_meta("focus_key", key)
	for i in choices.size():
		list.add_item(str(choices[i].label))
		if choices[i].is_chosen:
			list.select(i)
	list.disabled = off
	list.item_selected.connect(picked)
	return list


static func _carry_out(core: CoreProxy, command: Variant) -> void:
	var result: Dictionary = await core.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))
