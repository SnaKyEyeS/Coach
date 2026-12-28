extends SettingsPage
## The settings, made from the core's schema: a setting it adds appears here by
## itself, in the card of its group. Beside them the intervals.icu account, the
## coach and where the data is. Reads `settings`, `sync` and `system`.
## Provisional: the mock-up is not yet reviewed.

## The sections that stand in the left column, in this order. A setting stands in
## the card of the section the core gives it; another section gets its own.
const LEFT := ["Display", "Riding"]
const INTERVALS := "intervals.icu"
const COACH := "Coach"

## The fields of the account. The key's is kept from one rebuild to the next and
## emptied once sent: the key is in no other place here.
var _athlete := ""
var _key := LineEdit.new()
## The dialog that asks for a folder; kept while the screen is made anew.
var folder_dialog: FileDialog


func watched() -> Array[String]:
	return ["settings", "sync", "system", "gearing"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func _ready() -> void:
	_key.secret = true
	_key.custom_minimum_size = Vector2(220, Tokens.TARGET)
	_key.set_meta("focus_key", "api key")
	_key.placeholder_text = "paste it here"
	super()
	if core.status() == "ready":
		core.act("measure_data")


func _notification(what: int) -> void:
	if what == NOTIFICATION_PREDELETE and is_instance_valid(_key) and not _key.get_parent():
		_key.free()


func refresh() -> void:
	# Taken out before the page it is on is thrown away.
	if _key.get_parent():
		_key.get_parent().remove_child(_key)
	super()


func compose() -> Control:
	var items: Array = core.object("settings").get("items", [])
	if items.is_empty():
		return page(UI.label("Waiting for the settings…", "Muted"))
	var cards := {}
	for item in items:
		var card := str(item.section)
		if not cards.has(card):
			cards[card] = []
		cards[card].append(item)
	var left: Array = []
	var right: Array = [_intervals(cards.get(INTERVALS, [])), _coach(cards.get(COACH, []))]
	for name_of in LEFT:
		var after: Array = [_gearing()] if name_of == "Riding" else []
		left.append(_card(name_of, cards.get(name_of, []), [], after))
	for name_of in cards:
		if not name_of in LEFT and name_of != INTERVALS and name_of != COACH:
			left.append(_card(name_of, cards[name_of]))
	left.append(_data())

	var columns := BoxContainer.new()
	columns.vertical = layout_key() == "narrow"
	columns.add_theme_constant_override("separation", 24)
	for side in [left, right]:
		var column := UI.vbox(16, side)
		column.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		columns.add_child(UI.expand(column))
	return page(columns)


func _card(heading: String, items: Array, before: Array = [], after: Array = []) -> Control:
	after = after.filter(func(one: Variant) -> bool: return one != null)
	if items.is_empty() and before.is_empty() and after.is_empty():
		return null
	return UI.card(heading, before + items.map(_setting) + after, 14)


# --- The bicycle's gears: one row, the rest in a pop-up. ----------------------

## Null where the core has not said what gears there are.
func _gearing() -> Control:
	var said := core.object("gearing")
	if said.is_empty():
		return null
	var gearing := CoreTypes.GearingState.new(said)
	var words := UI.vbox(2, [UI.paragraph("Your bicycle's gears", "", 1.3),
		UI.paragraph("Chainrings and cassette, as on the bike you ride outside.", "SmallMuted", 1.4)])
	if gearing.is_assumed:
		words.add_child(UI.paragraph("Assumed until you say what yours are.", "SmallMuted", 1.4))
	words.custom_minimum_size.x = 220
	var open := UI.button(gearing.text + "   ›", "Dropdown", open_gearing)
	open.set_meta("focus_key", "gearing")
	open.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.flow(10, [UI.expand(words), open])
	row.set_meta("setting", "gearing")
	return row


func open_gearing() -> void:
	var editor := GearingEditor.new(core)
	editor.done.connect(shell.close_popover)
	shell.open_popover(Popover.new(editor, GearingEditor.WIDTH))


# --- One setting, by the kind of values it takes. ----------------------------

func _setting(item: Dictionary) -> Control:
	var words := UI.vbox(2, [UI.paragraph(str(item.label), "", 1.3)])
	if str(item.help):
		words.add_child(UI.paragraph(str(item.help), "SmallMuted", 1.4))
	var unavailable := Format.text(item, "unavailable_text")
	if unavailable:
		var why := UI.paragraph(unavailable, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(why)
	var problem := Format.text(item, "problem_text")
	if problem:
		var what := UI.paragraph(problem, "SmallMuted", 1.4)
		what.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(what)
	# What holds while it is empty.
	var in_use := Format.text(item, "in_use_text")
	if in_use:
		words.add_child(UI.paragraph("In use: " + in_use, "SmallMuted", 1.4))
	var control := _control(item)
	if unavailable:
		var buttons := control.find_children("*", "BaseButton", true, false)
		if control is BaseButton:
			buttons.append(control)
		for button: BaseButton in buttons:
			button.disabled = true
	words.custom_minimum_size.x = 220
	var row := UI.flow(10, [UI.expand(words), control])
	row.set_meta("setting", str(item.key))
	return row


func _control(item: Dictionary) -> Control:
	var key := str(item.key)
	match str(item.form_kind):
		"toggle":
			return _segments(key, [["false", "Off"], ["true", "On"]], "true" if item.value else "false",
				func(value: String) -> void:
					var ask := Format.text(item, "confirm_text")
					if value == "true" and ask and not item.value:
						_ask(key, ask)
					else:
						_give(key, value == "true"))
		"choice":
			return _choice(key, item.options)
		"integer":
			return _number(key, item, true)
		"number":
			return _number(key, item, false)
		"text":
			var field := TextField.new("", str(item.value), key)
			(field.get_child(0) as CanvasItem).visible = false
			field.edit.custom_minimum_size.x = 260
			field.committed.connect(func(text: String) -> void: _give(key, text))
			return field
		"folder":
			var folder := FolderField.new(str(item.value), str(item.value_text), key)
			folder.asked.connect(choose_folder.bind(key, str(item.label), str(item.value)))
			folder.cleared.connect(func() -> void: _give(key, ""))
			return folder
	return UI.label("This version cannot change it", "SmallMuted")


## Asks for a folder with the computer's own dialog, and gives the setting what is chosen.
func choose_folder(key: String, title: String, current: String) -> void:
	if folder_dialog:
		folder_dialog.queue_free()
	folder_dialog = UI.folder_dialog(title, current, func(path: String) -> void: _give(key, path))
	add_child(folder_dialog, false, Node.INTERNAL_MODE_BACK)
	folder_dialog.popup_centered(Vector2i(800, 560))


## One of the core's offers, each with its own command. More than three go in a
## list that opens; long names otherwise stand one under the other.
func _choice(key: String, offers: Array) -> Control:
	if offers.size() > 3:
		return _list(key, offers)
	var options: Array = []
	var length := 0
	var current := ""
	for offer: Dictionary in offers:
		var value := str(offer.command.set_setting.value)
		options.append([value, str(offer.label)])
		length += str(offer.label).length()
		if offer.is_chosen:
			current = value
	var choose := func(value: String) -> void:
		for offer: Dictionary in offers:
			if str(offer.command.set_setting.value) == value:
				_send(offer.command)
	return _radios(key, options, current, choose) if length > 40 else _segments(key, options, current, choose)


func _list(key: String, offers: Array) -> OptionButton:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(260, Tokens.TARGET)
	list.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	list.set_meta("focus_key", key)
	for i in offers.size():
		list.add_item(str(offers[i].label))
		list.set_item_disabled(i, offers[i].refused_text != null)
		if offers[i].is_chosen:
			list.select(i)
	list.item_selected.connect(func(index: int) -> void: _send(offers[index].command))
	return list


func _send(command: Variant) -> void:
	var proxy := core
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", "The core refused the command.")))


func _segments(key: String, options: Array, current: String, choose: Callable) -> Control:
	var choice := Segmented.new(options, current)
	for button in choice.find_children("*", "Button", true, false):
		button.set_meta("focus_key", "%s=%s" % [key, button.get_meta("value")])
	choice.chosen.connect(choose)
	choice.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return choice


## One frame round the choices, the chosen one filled: they read as one control.
func _radios(key: String, options: Array, current: String, choose: Callable) -> Control:
	var group := ButtonGroup.new()
	var rows := UI.vbox(0)
	for option in options:
		var button := CheckBox.new()
		button.text = option[1]
		button.button_group = group
		button.button_pressed = option[0] == current
		button.custom_minimum_size = Vector2(300, Tokens.TARGET)
		button.set_meta("focus_key", "%s=%s" % [key, option[0]])
		button.pressed.connect(choose.bind(option[0]))
		for colour in ["font_color", "font_pressed_color", "font_hover_color", "font_hover_pressed_color",
				"font_focus_color"]:
			button.add_theme_color_override(colour, Tokens.c("text"))
		for state in ["normal", "hover", "pressed", "hover_pressed"]:
			var fill := Tokens.c("card_head") if option[0] == current else Color.TRANSPARENT
			if option[0] != current and state.begins_with("hover"):
				fill = Color(Tokens.c("text"), 0.06)
			button.add_theme_stylebox_override(state, ThemeBuilder.pad(ThemeBuilder.box(fill, Color.TRANSPARENT, 6), 10, 4))
		rows.add_child(button)
	var frame := PanelContainer.new()
	frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line_strong"), 8), 1, 1))
	frame.add_child(rows)
	return frame


func _number(key: String, form: Dictionary, whole: bool) -> Control:
	var value: Variant = form.value
	var span: float = form.max - form.min
	var step := 1.0 if span <= 20 else 5.0 if span <= 100 else 10.0
	var proxy := core
	var put := func(to: float) -> Signal:
		var held := clampf(to, form.min, form.max)
		return proxy.send({"set_setting": {"key": key, "value": int(round(held)) if whole else held}})
	var stepper := Stepper.new(str(form.label), Format.plain(value), key, str(form.unit))
	stepper.count(proxy, key, float(value), form.min, form.max, step, put)
	stepper.committed.connect(func(text: String) -> void:
		var typed := text.replace(",", ".")
		if typed.is_valid_float():
			_give(key, int(round(clampf(typed.to_float(), form.min, form.max))) if whole else clampf(typed.to_float(), form.min, form.max))
		else:
			core.failed.emit("“%s” is not a number." % text)
			queue_refresh())
	return stepper


## Turns a setting on only after the core's question was answered.
func _ask(key: String, question: String) -> void:
	var yes := UI.button("Yes, send them", "Primary", func() -> void:
		shell.close_popover()
		_give(key, true))
	var no := UI.button("Not now", "", func() -> void: shell.close_popover())
	var layer := Popover.new(UI.vbox(18, [UI.paragraph(question, "Lead", 1.4), UI.flow(10, [yes, no])]), 460.0)
	# Whatever was answered, the switch shows what holds.
	layer.closed.connect(queue_refresh)
	shell.open_popover(layer)


func _give(key: String, value: Variant) -> void:
	core.act("set_setting", {"key": key, "value": value})


# --- The account, the coach and the data. ------------------------------------

func _intervals(items: Array) -> Control:
	var sync := core.object("sync")
	var connected := str(sync.get("account", "not_connected")) != "not_connected"
	var asked: Array = []
	var question: Variant = sync.get("question")
	if question is Dictionary:
		var answers: Array = []
		# The advised one first: it is chosen already.
		var offers: Array = question.offers.duplicate()
		offers.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.is_advised and not b.is_advised)
		for offer: Dictionary in offers:
			var button := UI.button(str(offer.label), "Primary" if offer.is_advised else "",
				_send.bind(offer.command))
			button.set_meta("focus_key", "question " + str(offer.action))
			answers.append(button)
		asked.append(UI.panel("Well", UI.vbox(10, [UI.paragraph(str(question.text), "Lead", 1.4),
			UI.paragraph(str(question.rides), "Muted", 1.45), UI.flow(10, answers)])))
	var dot := DeviceStatus.Dot.new(Tokens.c("good" if connected else "muted"), not connected)
	var line := Format.text(sync, "account_text")
	var status := Format.text(sync, "state_text")
	if connected and status:
		line += " · " + status
	var before: Array = [UI.hbox(10, [dot, UI.expand(UI.paragraph(line, "", 1.3))])]
	var problem := Format.text(sync, "problem_text", Format.text(sync, "compare_problem_text"))
	if problem:
		var why := UI.paragraph(problem, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		before.append(why)
	if connected:
		var differences := Format.text(sync, "differences_text")
		if differences:
			before.append(UI.label(differences, "Muted"))
		var now := UI.button("Sync now", "", func() -> void: core.act("sync_now"))
		now.disabled = sync.get("is_busy", false)
		var leave := UI.button("Disconnect", "", func() -> void: core.act("disconnect_intervals"))
		before.append(UI.flow(10, [now, leave]))
	else:
		var athlete := TextField.new("Athlete id (in intervals.icu under Settings, at the bottom)", _athlete, "athlete id")
		athlete.edit.text_changed.connect(func(text: String) -> void: _athlete = text)
		if _key.get_parent():
			_key.get_parent().remove_child(_key)
		var show := CheckBox.new()
		show.text = "Show"
		show.button_pressed = not _key.secret
		show.custom_minimum_size.y = Tokens.TARGET
		show.set_meta("focus_key", "show api key")
		show.toggled.connect(func(on: bool) -> void: _key.secret = not on)
		var connect_button := UI.button("Connect", "Primary", _connect_account)
		before.append_array([athlete, UI.vbox(6, [UI.label("API key (in intervals.icu under Settings, in Developer Settings)", "SmallMuted"),
			UI.hbox(10, [UI.expand(_key), show])]), connect_button])
	var after: Array = [UI.paragraph("The app works without it. It is where rides, plan and profile are mirrored.", "SmallMuted", 1.45)]
	return _card(INTERVALS, items, asked + before, after)


func _connect_account() -> void:
	var athlete := _athlete.strip_edges()
	if athlete.is_empty() or _key.text.strip_edges().is_empty():
		core.failed.emit("Give both the athlete id and the API key.")
		return
	core.act("connect_intervals", {"athlete_id": athlete, "api_key": _key.text.strip_edges()})
	_key.clear()
	# The next one typed is hidden again.
	_key.secret = true


func _coach(items: Array) -> Control:
	var ready := str(core.object("system").get("coach_state", "unknown")) == "ready"
	var said := Format.text(core.object("system"), "coach_text", Format.text(core.object("system"), "coach_state_text"))
	var broken := shell.chat.broken()
	if broken:
		said = broken
	var dot := DeviceStatus.Dot.new(Tokens.c("good" if ready and not broken else "muted"), not ready)
	var before: Array = [UI.hbox(10, [dot, UI.expand(UI.paragraph(said, "", 1.4))]),
		UI.paragraph("The coach uses whatever login Claude Code has on this computer. This app stores no account.", "SmallMuted", 1.45)]
	var buttons: Array = [UI.button("Check again", "", func() -> void: shell.chat.check()),
		UI.button("Open the coach", "", func() -> void: shell.go("home", {"coach": true}))]
	if broken:
		buttons.push_front(UI.button("Start it again", "Primary", func() -> void: shell.chat.restart()))
	before.append(UI.flow(10, buttons))
	return _card(COACH, items, before)


func _data() -> Control:
	var system := core.object("system")
	var folder := Format.text(system, "data_directory_path")
	var path := LineEdit.new()
	path.text = folder
	path.editable = false
	path.custom_minimum_size.y = Tokens.TARGET
	path.set_meta("focus_key", "data folder")
	var about := "Rides, plans, workouts, profile and coach conversations"
	var taken := Format.text(system, "data_size_text")
	if taken:
		about += " · " + taken
	var open := UI.button("Open folder", "", func() -> void: OS.shell_open(folder))
	open.disabled = folder.is_empty()
	open.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	var parts: Array = [path, UI.paragraph(about, "SmallMuted", 1.4)]
	var backup := Format.text(system, "backup_text")
	if backup:
		parts.append(UI.paragraph(backup, "SmallMuted", 1.4))
	parts.append(open)
	return UI.card("Where your data is", parts, 10)
