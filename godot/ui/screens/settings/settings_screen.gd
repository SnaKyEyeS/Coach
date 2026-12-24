extends Screen
## The settings, made from the core's schema: a setting it adds appears here by
## itself, in the card of its group. Beside them the intervals.icu account, the
## coach and where the data is. Reads `settings`, `sync` and `system`.
## Provisional: the mock-up is not yet reviewed.

## The card each group of settings stands in; another group gets its own.
const CARDS := {"interface": "Display", "ride": "Riding", "route": "Riding", "worlds": "Riding",
	"strava": "Riding", "sync": "intervals.icu", "coach": "Coach"}
const LEFT := ["Display", "Riding"]
const INTERVALS := "intervals.icu"
const COACH := "Coach"

## The fields of the account. The key's is kept from one rebuild to the next and
## emptied once sent: the key is in no other place here.
var _athlete := ""
var _key := LineEdit.new()


func watched() -> Array[String]:
	return ["settings", "sync", "system"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func escape() -> void:
	shell.go("home")


func _ready() -> void:
	_key.secret = true
	_key.custom_minimum_size = Vector2(220, Tokens.TARGET)
	_key.set_meta("focus_key", "api key")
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
		return UI.margin(UI.label("Waiting for the settings…", "Muted"), 24, 24)
	var cards := {}
	for item in items:
		var card: String = CARDS.get(item.group, str(item.group).capitalize())
		if not cards.has(card):
			cards[card] = []
		cards[card].append(item)
	var left: Array = []
	var right: Array = [_intervals(cards.get(INTERVALS, [])), _coach(cards.get(COACH, []))]
	for name_of in LEFT:
		left.append(_card(name_of, cards.get(name_of, [])))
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
	var scroll := UI.scroll(UI.margin(UI.vbox(16, [UI.label("Settings", "H2"), columns]), 24, 24))
	scroll.set_meta("scroll_key", "page")
	return scroll


func _card(heading: String, items: Array, before: Array = [], after: Array = []) -> Control:
	if items.is_empty() and before.is_empty() and after.is_empty():
		return null
	return UI.card(heading, before + items.map(_setting) + after, 14)


# --- One setting, by the kind of values it takes. ----------------------------

func _setting(item: Dictionary) -> Control:
	var words := UI.vbox(2, [UI.paragraph(str(item.label), "", 1.3)])
	if str(item.help):
		words.add_child(UI.paragraph(str(item.help), "SmallMuted", 1.4))
	var unavailable := Format.text(item, "unavailable")
	if unavailable:
		var why := UI.paragraph(unavailable, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(why)
	var control := _control(item)
	if unavailable:
		for button in control.find_children("*", "BaseButton", true, false):
			button.disabled = true
	words.custom_minimum_size.x = 220
	var row := UI.flow(10, [UI.expand(words), control])
	row.set_meta("setting", str(item.key))
	return row


func _control(item: Dictionary) -> Control:
	var key := str(item.key)
	var form: Variant = item.form
	if form is String and form == "toggle":
		return _segments(key, [["false", "Off"], ["true", "On"]], "true" if item.value else "false",
			func(value: String) -> void: _give(key, value == "true"))
	if form is Dictionary and form.has("choice"):
		var options: Array = []
		var length := 0
		for option in form.choice:
			options.append([str(option.value), str(option.label)])
			length += str(option.label).length()
		var choose := func(value: String) -> void: _give(key, value)
		# Long names stand one under the other.
		return _radios(key, options, str(item.value), choose) if length > 40 \
			else _segments(key, options, str(item.value), choose)
	if form is Dictionary and form.has("integer"):
		return _number(key, item.value, form.integer, true)
	if form is Dictionary and form.has("number"):
		return _number(key, item.value, form.number, false)
	if form is String and form == "text":
		var field := TextField.new("", str(item.value), key)
		field.get_child(0).visible = false
		field.edit.custom_minimum_size.x = 260
		field.committed.connect(func(text: String) -> void: _give(key, text))
		return field
	return UI.label("This version cannot change it", "SmallMuted")


func _segments(key: String, options: Array, current: String, choose: Callable) -> Control:
	var choice := Segmented.new(options, current)
	for button in choice.find_children("*", "Button", true, false):
		button.set_meta("focus_key", "%s=%s" % [key, button.get_meta("value")])
	choice.chosen.connect(choose)
	choice.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return choice


func _radios(key: String, options: Array, current: String, choose: Callable) -> Control:
	var group := ButtonGroup.new()
	var buttons: Array = []
	for option in options:
		var button := CheckBox.new()
		button.text = option[1]
		button.theme_type_variation = "Quiet"
		button.button_group = group
		button.button_pressed = option[0] == current
		button.custom_minimum_size.y = Tokens.TARGET
		button.set_meta("focus_key", "%s=%s" % [key, option[0]])
		button.pressed.connect(choose.bind(option[0]))
		buttons.append(button)
	return UI.vbox(2, buttons)


func _number(key: String, value: Variant, form: Dictionary, whole: bool) -> Control:
	var span: float = form.max - form.min
	var step := 1.0 if span <= 20 else 5.0 if span <= 100 else 10.0
	var put := func(to: float) -> void:
		var held := clampf(to, form.min, form.max)
		_give(key, int(round(held)) if whole else held)
	var less := UI.icon_button("−", "Less: " + key, func() -> void: put.call(float(value) - step))
	var more := UI.icon_button("+", "More: " + key, func() -> void: put.call(float(value) + step))
	less.disabled = float(value) <= form.min
	more.disabled = float(value) >= form.max
	var field := TextField.new("", Format.plain(value), key)
	field.get_child(0).visible = false
	field.edit.custom_minimum_size.x = 70
	field.edit.alignment = HORIZONTAL_ALIGNMENT_CENTER
	field.committed.connect(func(text: String) -> void:
		var typed := text.replace(",", ".")
		if typed.is_valid_float():
			put.call(typed.to_float())
		else:
			queue_refresh())
	var parts: Array = [less, field, more]
	if str(form.unit):
		parts.append(UI.label(str(form.unit), "Muted"))
	return UI.hbox(6, parts)


func _give(key: String, value: Variant) -> void:
	core.act("set_setting", {"key": key, "value": value})


# --- The account, the coach and the data. ------------------------------------

func _intervals(items: Array) -> Control:
	var sync := core.object("sync")
	var connected := str(sync.get("account", "not_connected")) != "not_connected"
	var status := Format.text(sync, "status")
	var dot := DeviceStatus.Dot.new(Tokens.c("good" if connected else "muted"), not connected)
	var line := "Connected" if connected else "Not connected"
	if connected and status:
		line += " · " + status
	var before: Array = [UI.hbox(10, [dot, UI.expand(UI.paragraph(line, "", 1.3))])]
	var problem := Format.text(sync, "problem", Format.text(sync, "compare_problem"))
	if problem:
		var why := UI.paragraph(problem, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		before.append(why)
	if connected:
		var count: int = sync.get("differences", []).size()
		if count > 0:
			before.append(UI.label("%d difference%s between here and intervals.icu" % [count, "" if count == 1 else "s"], "Muted"))
		var now := UI.button("Sync now", "", func() -> void: core.act("sync_now"))
		now.disabled = sync.get("is_busy", false)
		var leave := UI.button("Disconnect", "", func() -> void: core.act("disconnect_intervals"))
		before.append(UI.flow(10, [now, leave]))
	else:
		var athlete := TextField.new("Athlete id (in intervals.icu under Settings, at the bottom)", _athlete, "athlete id")
		athlete.edit.text_changed.connect(func(text: String) -> void: _athlete = text)
		if _key.get_parent():
			_key.get_parent().remove_child(_key)
		var connect_button := UI.button("Connect", "Primary", _connect_account)
		before.append_array([athlete, UI.vbox(6, [UI.label("API key", "SmallMuted"), _key]), connect_button])
	var after: Array = [UI.paragraph("The app works without it. It is where rides, plan and profile are mirrored.", "SmallMuted", 1.45)]
	return _card(INTERVALS, items, before, after)


func _connect_account() -> void:
	var athlete := _athlete.strip_edges()
	if athlete.is_empty() or _key.text.strip_edges().is_empty():
		return
	core.act("connect_intervals", {"athlete_id": athlete, "api_key": _key.text.strip_edges()})
	_key.clear()


func _coach(items: Array) -> Control:
	var coach: Variant = core.object("system").get("coach", "unknown")
	var ready: bool = coach is Dictionary and coach.has("ready")
	var said := Format.text(core.object("system"), "coach_text")
	if ready:
		var plan := Format.text(coach.ready, "subscription")
		said = "Claude Code found, signed in" + (" with a %s subscription" % plan if plan else "")
	elif not said:
		said = "Not looked at yet."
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
	var folder := Format.text(system, "data_directory")
	var path := LineEdit.new()
	path.text = folder
	path.editable = false
	path.custom_minimum_size.y = Tokens.TARGET
	path.set_meta("focus_key", "data folder")
	var about := "Rides, plans, workouts, profile and coach conversations"
	var taken := Format.text(system, "data_size")
	if taken:
		about += " · " + taken
	var open := UI.button("Open folder", "", func() -> void: OS.shell_open(folder))
	open.disabled = folder.is_empty()
	open.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	return UI.card("Where your data is", [path, UI.paragraph(about, "SmallMuted", 1.4), open], 10)
