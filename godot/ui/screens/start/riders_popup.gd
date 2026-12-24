extends VBoxContainer
## The pop-up "Riders and attacks" of the Race page: a row for each rider, the
## profile with the attacks as flags that can be dragged, one more rider, the
## same race with other events. An attack's chip gives way to what can be
## changed about it, in the same pop-up: Escape goes back from there. All of it
## in the core's words and offers (`race_setup`), and every name and id taken
## from the latest state.

signal done

## How wide it is, and the profile under the list.
const WIDTH := 1040.0
const PROFILE := 120.0
## The columns of a row.
const NAME := 96
const STYLE := 140
const LEVEL := 128
const MASS := 64
const ATTACKS := 150
## A row's controls.
const HIGH := 36
const GAP := 12
## The least the list is left in a low window.
const LIST := 100.0

var _core: CoreProxy
var _window: Vector2
var _race: CoreTypes.RaceSetup
## The attack that is open: [rider's id, attack's id], or nothing.
var _open: Array = []
## The rider whose name is typed.
var _renaming := ""
## The profile's flag the keys move, and where they asked for each.
var _chosen := ""
var _asked := {}
var _profile: RouteProfile
var _list: ScrollContainer
var _building := false
var _waiting := false
## After one rider more, the list shows its end.
var _to_end := false


## `window` is the size the pop-up is laid out in.
func _init(core: CoreProxy, window: Vector2) -> void:
	_core = core
	_window = window
	add_theme_constant_override("separation", 10)


func _ready() -> void:
	_core.changed.connect(_on_changed)
	rebuild()


func _on_changed(area: String) -> void:
	if area in ["race_setup", "chosen_route"]:
		_rebuild_later()


func _rebuild_later() -> void:
	if not _waiting:
		_waiting = true
		rebuild.call_deferred()


## Makes it anew; what has the keyboard, what is typed and how far the list is
## scrolled stay. A list that is open or a flag under the pointer is waited for.
func rebuild() -> void:
	_waiting = false
	if not is_inside_tree():
		return
	var state := CoreTypes.race_setup(_core)
	if state == null or state.race == null:
		done.emit()
		return
	for list: OptionButton in find_children("*", "OptionButton", true, false):
		if list.get_popup().visible:
			if not list.get_popup().popup_hide.is_connected(_rebuild_later):
				list.get_popup().popup_hide.connect(_rebuild_later, CONNECT_DEFERRED)
			return
	if is_instance_valid(_profile) and _profile.is_dragging():
		_profile.gui_input.connect(func(_event: InputEvent) -> void:
			if not _profile.is_dragging():
				_rebuild_later(), CONNECT_DEFERRED)
		return
	_race = state.race
	var focus := get_viewport().gui_get_focus_owner()
	var key := ""
	var typed: Variant = null
	if focus != null and is_ancestor_of(focus):
		key = str(focus.get_meta("focus_key", ""))
		if focus.get_parent() is TextField:
			typed = (focus.get_parent() as TextField).hold()
	var scrolled := _list.scroll_vertical if is_instance_valid(_list) else 0
	_building = true
	UI.clear(self)
	_compose()
	_building = false
	var found := false
	for node: Control in find_children("*", "Control", true, false):
		if not key.is_empty() and str(node.get_meta("focus_key", "")) == key:
			node.grab_focus()
			found = true
			if typed != null and node.get_parent() is TextField:
				(node.get_parent() as TextField).resume(typed)
			break
	# What had the keyboard is gone, as a rider who was taken out.
	if not key.is_empty() and not found:
		_focus_on("done")
	_fit.call_deferred(scrolled)


func _focus_on(key: String) -> void:
	for node: Control in find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key:
			node.grab_focus()
			return


## The list takes what the window leaves it, and scrolls in that.
func _fit(scrolled := 0) -> void:
	if not is_instance_valid(_list) or not _list.is_inside_tree():
		return
	_list.custom_minimum_size.y = 0
	var rest := get_combined_minimum_size().y
	var room := _window.y - 2.0 * Popover.EDGE - 2.0 * Tokens.PADDING.dialog - 2.0 - rest
	var rows := (_list.get_child(0) as Control).get_combined_minimum_size().y
	_list.custom_minimum_size.y = clampf(rows, 0.0, maxf(room, LIST))
	if _to_end:
		_to_end = false
		_list.set_deferred("scroll_vertical", int(rows))
	else:
		_list.set_deferred("scroll_vertical", scrolled)


func _compose() -> void:
	var attack := _open_attack()
	if attack == null:
		_open = []
	var title := UI.label("Riders and attacks" if attack == null else "Attack by " + _open_name(), "H2")
	title.name = "Title"
	var count := UI.label("%s and you" % _race.bot_count.text, "SmallMuted")
	count.size_flags_vertical = Control.SIZE_SHRINK_END
	add_child(UI.hbox(16, [title, UI.spacer(), count]))
	if attack == null:
		add_child(_heads())
	_list = UI.scroll(_rows() if attack == null else _editor(attack))
	_list.name = "List"
	add_child(_list)
	add_child(_road())
	var hint := UI.paragraph("Drag a flag to move an attack, or choose it with Tab and the arrows. Riders "
		+ "without one attack when their style tells them to.", "SmallMuted", 1.3)
	add_child(hint)
	add_child(_foot())


func _cell(width: int, control: Control) -> Control:
	control.custom_minimum_size.x = width
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return control


func _heads() -> Control:
	var line := UI.hbox(GAP, [
		_cell(NAME, UI.label("Rider", "SmallMuted")),
		_cell(STYLE, UI.label("Style", "SmallMuted")),
		_cell(LEVEL + 2 * Stepper.BUTTON + 2, UI.label("Level, of your FTP", "SmallMuted")),
		_cell(MASS + 2 * Stepper.BUTTON + 2, UI.label("Weight", "SmallMuted")),
		UI.expand(_cell(ATTACKS, UI.label("Attacks", "SmallMuted"))),
	])
	return line


func _rows() -> Control:
	var rows := UI.vbox(4)
	rows.name = "Rows"
	for bot in _race.bots:
		rows.add_child(UI.rule())
		rows.add_child(_row(bot))
	# Room for the scroll bar and the ring of what has the keyboard.
	return UI.margin(rows, 3, 3, 14, 3)


func _row(bot: CoreTypes.RaceBot) -> Control:
	var attacks := UI.flow(6)
	UI.expand(attacks)
	attacks.custom_minimum_size.x = ATTACKS
	attacks.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	for attack in bot.attacks:
		attacks.add_child(_chip(bot, attack))
	var remove: Control = UI.spacer()
	for offer in bot.offers:
		if offer.action == CoreTypes.Action.ADD:
			var add := UI.button(offer.label, "Link", func() -> void: _send(offer.command), HIGH - 2)
			add.set_meta("focus_key", "attack " + bot.id)
			_refuse(add, offer)
			attacks.add_child(add)
		elif offer.action == CoreTypes.Action.REMOVE:
			var cross := UI.button("×", "Quiet", func() -> void: _send(offer.command), HIGH - 2)
			cross.add_theme_font_size_override("font_size", 18)
			cross.tooltip_text = "%s %s" % [offer.label, bot.name]
			cross.set_meta("focus_key", "remove " + bot.id)
			_refuse(cross, offer)
			remove = cross
	var line := UI.hbox(GAP, [_cell(NAME, _name(bot)), _cell(STYLE, _style(bot)), _level(bot), _mass(bot),
		attacks, _cell(Stepper.BUTTON, remove)])
	line.set_meta("bot", bot.id)
	line.custom_minimum_size.y = HIGH
	return line


func _refuse(button: Button, offer: CoreTypes.Offer) -> void:
	if offer.refused_text != null:
		button.disabled = true
		button.tooltip_text = str(offer.refused_text)


## His name, which is pressed to type another.
func _name(bot: CoreTypes.RaceBot) -> Control:
	var rename: CoreTypes.Offer = null
	for offer in bot.offers:
		if offer.action == CoreTypes.Action.RENAME:
			rename = offer
	if rename == null:
		return UI.label(bot.name)
	if _renaming != bot.id:
		var button := UI.button(bot.name, "Back", func() -> void:
			_renaming = bot.id
			rebuild()
			_focus_on("name " + bot.id), HIGH - 2)
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		button.add_theme_color_override("font_color", Tokens.c("text"))
		button.add_theme_font_override("font", Fonts.face("medium"))
		button.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		button.tooltip_text = "%s %s" % [rename.label, bot.name]
		button.set_meta("focus_key", "rename " + bot.id)
		_refuse(button, rename)
		return button
	var field := TextField.new("", bot.name, "name " + bot.id)
	(field.get_child(0) as CanvasItem).visible = false
	field.edit.custom_minimum_size = Vector2(NAME, HIGH - 2)
	field.edit.add_theme_font_size_override("font_size", Tokens.size("body"))
	var id := bot.id
	field.committed.connect(func(text: String) -> void:
		_renaming = ""
		if not text.is_empty():
			_send({"edit_race_bot": {"bot_id": id, "change": {"name": text}}}))
	# Left with or without another name, it is a name again.
	var close := func() -> void:
		if not _building and _renaming == id:
			_renaming = ""
			_rebuild_later()
	field.edit.focus_exited.connect(close)
	field.edit.text_submitted.connect(func(_text: String) -> void: close.call())
	return field


func _style(bot: CoreTypes.RaceBot) -> Control:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(STYLE, HIGH - 2)
	list.set_meta("focus_key", "style " + bot.id)
	var styles := bot.styles
	for i in styles.size():
		list.add_item(styles[i].label)
		list.set_item_disabled(i, styles[i].refused_text != null)
		if styles[i].is_chosen:
			list.select(i)
	list.item_selected.connect(func(index: int) -> void: _send(styles[index].command))
	return list


func _level(bot: CoreTypes.RaceBot) -> Control:
	var level := bot.level
	var stepper := _stepper("level of " + bot.name, "level " + bot.id, level, LEVEL,
		func(value: int) -> void:
			_send({"edit_race_bot": {"bot_id": bot.id, "change": {"level_percent": value}}}))
	return stepper


## His weight. Pressing the words makes it the rider's own again.
func _mass(bot: CoreTypes.RaceBot) -> Control:
	var mass := bot.mass
	var stepper := _stepper("weight of " + bot.name, "mass " + bot.id, mass, MASS, func(value: int) -> void:
		_send({"edit_race_bot": {"bot_id": bot.id, "change": {"mass_kg": value}}}))
	var words := stepper.find_child("Value", true, false) as Label
	words.mouse_filter = Control.MOUSE_FILTER_STOP
	words.tooltip_text = "Press to give him your weight"
	words.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	words.gui_input.connect(func(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT:
			_send({"edit_race_bot": {"bot_id": bot.id, "change": {"mass_kg": null}}}))
	return stepper


func _stepper(name_of: String, key: String, amount: CoreTypes.Amount, width: int, send: Callable) -> Stepper:
	var value := amount.value
	var stepper := Stepper.new(name_of, amount.text, key, "", false)
	var words := stepper.find_child("Value", true, false) as Label
	words.custom_minimum_size.x = width
	stepper.less.disabled = value <= amount.least
	stepper.more.disabled = value >= amount.most
	stepper.stepped.connect(func(direction: int) -> void: send.call(value + direction))
	return stepper


func _chip(bot: CoreTypes.RaceBot, attack: CoreTypes.RaceAttack) -> Button:
	var bot_id := bot.id
	var id := attack.id
	var chip := UI.button(attack.text, "", func() -> void: _open_one(bot_id, id), HIGH - 2)
	chip.add_theme_font_size_override("font_size", Tokens.size("small"))
	chip.set_meta("focus_key", "chip " + id)
	if attack.problem_text != null:
		chip.add_theme_color_override("font_color", Tokens.c("warning"))
		chip.tooltip_text = str(attack.problem_text)
	return chip


func _open_one(bot_id: String, attack_id: String) -> void:
	_open = [bot_id, attack_id]
	rebuild()
	_focus_on("back")


func _open_attack() -> CoreTypes.RaceAttack:
	if _open.is_empty():
		return null
	for bot in _race.bots:
		if bot.id == _open[0]:
			for attack in bot.attacks:
				if attack.id == _open[1]:
					return attack
	return null


## The name of the rider whose attack is open.
func _open_name() -> String:
	for bot in _race.bots:
		if bot.id == _open[0]:
			return bot.name
	return ""


## Back to the list, the keyboard on the chip it came from.
func _close_one() -> void:
	var id: String = _open[1]
	_open = []
	rebuild()
	_focus_on("chip " + id)


func _editor(attack: CoreTypes.RaceAttack) -> Control:
	var back := UI.button("‹ Riders", "Back", _close_one, HIGH - 2)
	back.set_meta("focus_key", "back")
	back.custom_minimum_size.x = 72
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	var box := UI.vbox(10, [back, _fact("Where", attack.at_text)])
	if attack.problem_text != null:
		var problem := UI.paragraph(str(attack.problem_text), "", 1.4)
		problem.add_theme_color_override("font_color", Tokens.c("warning"))
		box.add_child(problem)
	box.add_child(_fact("How long", "", _choices("duration", attack.durations)))
	box.add_child(_fact("How hard", attack.strength_text, _choices("strength", attack.strengths)))
	for offer in attack.offers:
		if offer.action == CoreTypes.Action.REMOVE:
			var remove := UI.button(offer.label + " this attack", "", func() -> void:
				_open = []
				_send(offer.command)
				rebuild()
				_focus_on("done"), HIGH - 2)
			remove.set_meta("focus_key", "remove attack")
			remove.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			_refuse(remove, offer)
			box.add_child(remove)
	var frame := UI.margin(box, 3, 3, 14, 3)
	frame.name = "Editor"
	return frame


func _fact(name_of: String, words: String, control: Control = null) -> Control:
	var label := UI.label(name_of, "Muted")
	label.custom_minimum_size.x = NAME
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(GAP, [label, control])
	if words:
		var said := UI.label(words)
		said.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(said)
	row.custom_minimum_size.y = HIGH
	return row


func _choices(about: String, offers: Array[CoreTypes.Offer]) -> Control:
	var options: Array = []
	var chosen := ""
	for i in offers.size():
		options.append([str(i), offers[i].label])
		if offers[i].is_chosen:
			chosen = str(i)
	var segments := Segmented.new(options, chosen)
	segments.name = about
	var buttons := segments.find_children("*", "Button", true, false)
	for i in buttons.size():
		var button := buttons[i] as Button
		button.custom_minimum_size.y = HIGH - 2
		button.set_meta("focus_key", "%s %s" % [about, offers[i].label])
		button.disabled = offers[i].refused_text != null
		var told: Variant = offers[i].refused_text if offers[i].refused_text != null else offers[i].about_text
		button.tooltip_text = "" if told == null else str(told)
	segments.chosen.connect(func(value: String) -> void:
		if not offers[int(value)].is_chosen:
			_send(offers[int(value)].command))
	return segments


## The road with the attacks, which are dragged here.
func _road() -> Control:
	var route: Variant = _core.object("chosen_route").get("route")
	var preview: CoreTypes.RoutePreview = null
	if route != null:
		preview = CoreTypes.ShownRoute.new(route).preview
	_profile = RouteProfile.new(preview)
	_profile.over_a_race(_race.laps.value, _race.raw.length_m, _race.marks, _race.start_text, _race.end_text, true)
	_profile.name = "Profile"
	_profile.custom_minimum_size.y = PROFILE
	_profile.set_meta("focus_key", "race profile")
	_profile.chosen = _chosen
	_profile.asked = _asked
	_profile.moved.connect(func(id: String, at_m: float) -> void:
		_chosen = _profile.chosen
		_send({"move_race_attack": {"attack_id": id, "at_m": at_m}})
		_rebuild_later())
	_profile.picked.connect(func(id: String) -> void:
		for bot in _race.bots:
			for attack in bot.attacks:
				if attack.id == id:
					_open_one(bot.id, id)
					return)
	_profile.draw.connect(func() -> void: _chosen = _profile.chosen)
	return _profile


func _foot() -> Control:
	var row := UI.hbox(10)
	for offer in _race.offers:
		var is_add := offer.action == CoreTypes.Action.ADD
		if not is_add and offer.action != CoreTypes.Action.SHUFFLE:
			continue
		var button := UI.button(offer.label, "", func() -> void:
			_to_end = is_add
			_send(offer.command), HIGH)
		if offer.about_text != null:
			button.tooltip_text = str(offer.about_text)
		button.set_meta("focus_key", offer.action)
		_refuse(button, offer)
		row.add_child(button)
	row.add_child(UI.spacer())
	var finished := UI.button("Done", "Primary", func() -> void: done.emit(), HIGH)
	finished.set_meta("focus_key", "done")
	row.add_child(finished)
	return row


func _send(command: Variant) -> void:
	var proxy := _core
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", "The core refused the command.")))


## Escape goes back one step: from a name being typed, from an attack, and only
## then out of the pop-up, which is the shell's to do.
func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed or key.keycode != KEY_ESCAPE or key.echo:
		return
	for list: OptionButton in find_children("*", "OptionButton", true, false):
		if list.get_popup().visible:
			return
	if _renaming:
		var id := _renaming
		var field := get_viewport().gui_get_focus_owner()
		if field != null and field.get_parent() is TextField:
			(field.get_parent() as TextField).hold()
		_renaming = ""
		rebuild()
		_focus_on("rename " + id)
	elif not _open.is_empty():
		_close_one()
	else:
		return
	get_viewport().set_input_as_handled()
