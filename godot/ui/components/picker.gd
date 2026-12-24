class_name Picker
extends VBoxContainer
## A dialog in which one of several is chosen: a title, what there is, and Cancel
## and the button that uses the chosen one. A click selects, a double click or
## Enter selects and uses, the arrows move; Escape is the shell's. It reads
## `route_picker`, which the core fills while it is open.

## It is done with: whoever opened it closes it.
signal done

## How wide the dialog is at most, and the room its frame takes.
const WIDTH := 1216.0
const FRAME := 60.0

var core: CoreProxy
var shell: Shell
## What is selected, by the name the subclass gave it.
var selected := ""
var body := VBoxContainer.new()
var footer := HBoxContainer.new()
## The one that uses what is selected.
var use_button: Button
var _title: Label
var _about := UI.label("", "SmallMuted")
## The buttons that stand for a choice, by name, in the order of the arrows.
var _choices := {}


func _init(in_shell: Shell, title: String, use_text: String) -> void:
	shell = in_shell
	core = in_shell.core
	add_theme_constant_override("separation", 12)
	_title = UI.label(title, "H2")
	_about.size_flags_vertical = Control.SIZE_SHRINK_END
	add_child(UI.hbox(16, [_title, UI.spacer(), _about]))
	add_child(body)
	footer.add_theme_constant_override("separation", 10)
	use_button = UI.button(use_text, "Primary", func() -> void: use())
	add_child(footer)


func _ready() -> void:
	core.changed.connect(_on_changed)
	rebuild()


## How wide its content can be.
func room() -> float:
	return minf(WIDTH, get_viewport_rect().size.x * 0.94) - FRAME


## What the core offers to choose; none until it has said.
func worlds() -> Array[CoreTypes.WorldChoice]:
	var list: Array[CoreTypes.WorldChoice] = []
	var said: Variant = core.object("route_picker").get("worlds")
	if said != null:
		for one: Dictionary in said:
			list.append(CoreTypes.WorldChoice.new(one))
	return list


func _on_changed(area: String) -> void:
	if area == "route_picker":
		rebuild()


## Makes the content anew; what is selected stays, if it is still there.
func rebuild() -> void:
	# A closed dialog may still hear the core before it is freed.
	if not is_inside_tree():
		return
	var focus := get_viewport().gui_get_focus_owner()
	var had := "" if focus == null or not is_ancestor_of(focus) else str(focus.get_meta("focus_key", ""))
	_choices.clear()
	UI.clear(body)
	for child in footer.get_children():
		footer.remove_child(child)
		if child != use_button:
			child.queue_free()
	var about := PackedStringArray()
	var place: Variant = core.object("preparation").get("chosen_place")
	var ride: Variant = core.object("preparation").get("ride")
	if ride != null:
		about.append(str(ride.title))
	_about.text = " · ".join(about)
	if worlds().is_empty():
		body.add_child(UI.label("Waiting for the core…", "Muted"))
		selected = ""
	else:
		compose(place)
	footer.add_child(UI.label("Arrows choose · Enter uses · Esc closes", "TinyMuted"))
	compose_footer()
	footer.add_child(UI.spacer())
	footer.add_child(UI.button("Cancel", "", func() -> void: done.emit()))
	footer.add_child(use_button)
	_restyle()
	_focus.call_deferred(had)


func _focus(had: String) -> void:
	for node in find_children("*", "Button", true, false):
		if not had.is_empty() and str(node.get_meta("focus_key", "")) == had:
			(node as Button).grab_focus()
			return
	if _choices.has(selected):
		(_choices[selected] as Button).grab_focus()


## The content, from `worlds()`; `place` is what is chosen now.
func compose(_place: Variant) -> void:
	pass


## What stands left of Cancel.
func compose_footer() -> void:
	pass


## Sends what chooses the selected one.
func offer() -> CoreTypes.Offer:
	return null


## Adds a button that stands for the choice named `name_of`.
func choice(name_of: String, button: Button) -> void:
	_choices[name_of] = button
	button.set_meta("focus_key", "choice " + name_of)
	button.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	button.pressed.connect(func() -> void: select(name_of))
	button.gui_input.connect(func(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if click and click.double_click and click.button_index == MOUSE_BUTTON_LEFT:
			select(name_of)
			use())


func choices() -> Array:
	return _choices.keys()


func select(name_of: String) -> void:
	if name_of == selected:
		return
	selected = name_of
	_restyle()
	selection_changed()


func selection_changed() -> void:
	pass


## Marks the selected one and says whether it can be used.
func _restyle() -> void:
	for name_of: String in _choices:
		(_choices[name_of] as Button).theme_type_variation = "ChoiceChosen" if name_of == selected else "Choice"
	var chosen := offer()
	use_button.disabled = chosen == null or chosen.refused_text != null or not shell.is_ready_for_commands()
	use_button.tooltip_text = str(chosen.refused_text) if chosen != null and chosen.refused_text != null else ""


func use() -> void:
	var chosen := offer()
	if use_button.disabled or chosen == null:
		return
	if not chosen.is_chosen and chosen.command != null:
		_send(core, chosen.command)
	done.emit()


static func _send(to: CoreProxy, command: Variant) -> void:
	var result: Dictionary = await to.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		to.failed.emit(str(failure.get("message", "The core refused the command.")))


## How many choices an arrow moves; 0 if that arrow does nothing.
func steps(_key: Key) -> int:
	return 0


func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed:
		return
	# A button of the dialog that is not a choice keeps its keys.
	var focus := get_viewport().gui_get_focus_owner()
	if focus != null and not str(focus.get_meta("focus_key", "")).begins_with("choice "):
		return
	# Using one closes the dialog, which then has no viewport left.
	var viewport := get_viewport()
	if key.keycode in [KEY_ENTER, KEY_KP_ENTER]:
		viewport.set_input_as_handled()
		if not key.echo:
			use()
	elif key.keycode in [KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT]:
		var names := choices()
		var at := names.find(selected)
		var to := clampi(at + steps(key.keycode), 0, names.size() - 1)
		if at >= 0 and to != at:
			select(names[to])
			(_choices[selected] as Button).grab_focus()
		viewport.set_input_as_handled()
