extends SettingsPage
## The rows of a page of the settings: each made from the core's schema, by the
## kind of values it takes, in the card of its section.

## The coach's section, which has its own page.
const COACH := "Coach"

## The dialog that asks for a folder; kept while the screen is made anew.
var folder_dialog: FileDialog
## The command last asked and not answered by a page drawn anew, so that a
## second click does not ask it again.
var _asked := ""


func _card(heading: String, items: Array, before: Array = [], after: Array = []) -> Control:
	after = after.filter(func(one: Variant) -> bool: return one != null)
	if items.is_empty() and before.is_empty() and after.is_empty():
		return null
	return UI.card(heading, before + items.map(func(item: Dictionary) -> Control: return _setting(item)) + after, 14)


# --- One setting, by the kind of values it takes. ----------------------------

## `words_wide` is the least width of its words: where the control is wider than
## what that leaves, it goes under them.
func _setting(item: Dictionary, words_wide := 220.0) -> Control:
	var words := UI.vbox(2, [UI.paragraph(str(item.label), "", 1.3)])
	if str(item.help):
		words.add_child(UI.paragraph(str(item.help), "SmallMuted", 1.4))
	# The pedals are chosen and there are none: what counts meanwhile.
	var stand_in := Format.text(core.object("devices"), "stand_in_text")
	if str(item.key) == "ride.power_source" and stand_in and str(item.value) == "power_meter":
		words.add_child(UI.paragraph(stand_in, "Small", 1.4))
	var unavailable := Format.text(item, "unavailable_text")
	if unavailable:
		var why := UI.paragraph(unavailable, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(why)
	var control := _control(item)
	if unavailable:
		var buttons := control.find_children("*", "BaseButton", true, false)
		if control is BaseButton:
			buttons.append(control)
		for button: BaseButton in buttons:
			button.disabled = true
	words.custom_minimum_size.x = words_wide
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
			# What cannot be had lights nothing: none of it is what happens.
			return _choice(key, item.options, Format.text(item, "unavailable_text") != "")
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
func _choice(key: String, offers: Array, is_unavailable := false) -> Control:
	if offers.size() > 3:
		return _list(key, offers)
	var options: Array = []
	var length := 0
	var current := ""
	for offer: Dictionary in offers:
		var value := str(offer.command.set_setting.value)
		options.append([value, str(offer.label)])
		length += str(offer.label).length()
		if offer.is_chosen and not is_unavailable:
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
	var chosen := -1
	for i in offers.size():
		list.add_item(str(offers[i].label))
		list.set_item_disabled(i, offers[i].refused_text != null)
		if offers[i].is_chosen:
			chosen = i
	UI.cut_list(list)
	UI.choose_item(list, chosen)
	UI.core_list(list, func(index: int) -> void: _send(offers[index].command))
	return list


func _send(command: Variant) -> void:
	var said := JSON.stringify(command)
	if said == _asked:
		return
	_asked = said
	var proxy := core
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false):
		_asked = ""
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))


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
		# What is lit stays what the core says until it says otherwise.
		button.pressed.connect(func() -> void:
			for other: CheckBox in rows.get_children():
				other.set_pressed_no_signal(other.get_meta("value") == current)
			choose.call(option[0]))
		button.set_meta("value", option[0])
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
	var layer := Popover.new(UI.vbox(18, [UI.paragraph(question, "Lead", 1.4),
		SafeAnswers.row(no, yes, 10)]), 460.0)
	# Whatever was answered, the switch shows what holds.
	layer.closed.connect(queue_refresh)
	shell.open_popover(layer)


func _give(key: String, value: Variant) -> void:
	_send({"set_setting": {"key": key, "value": value}})
