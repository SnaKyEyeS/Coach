extends "res://ui/screens/settings/strava_card.gd"
## The settings, made from the core's schema: a setting it adds appears here by
## itself, in the card of its group. Beside them the intervals.icu account, the
## Strava account and where the data is; the coach's have their own page. Reads
## `settings`, `sync`, `system` and `strava`.
## Provisional: the mock-up is not yet reviewed.

## The sections that stand in the left column, in this order. A setting stands in
## the card of the section the core gives it; another section gets its own.
const LEFT := ["Display", "Riding"]
const INTERVALS := "intervals.icu"
## Set where they are used, not by a row here: the drawer's width is dragged.
const ELSEWHERE := [CoachSide.SETTING]

## The fields of the account. The key's is kept from one rebuild to the next and
## emptied once sent: the key is in no other place here.
var _athlete := ""
var _key := LineEdit.new()


func watched() -> Array[String]:
	return ["settings", "sync", "system", "gearing", "strava", "devices"]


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
	var strava: Array = []
	for item in items:
		if str(item.key) in ELSEWHERE:
			continue
		if Format.text(item, "group") == GROUP:
			strava.append(item)
			continue
		var card := str(item.section)
		if not cards.has(card):
			cards[card] = []
		cards[card].append(item)
	var left: Array = []
	var right: Array = [_intervals(cards.get(INTERVALS, [])), _strava(strava)]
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


# --- The bicycle's gears: one row, the rest in a pop-up. ----------------------

## Null where the core has not said what gears there are.
func _gearing() -> Control:
	var said := core.object("gearing")
	if said.is_empty():
		return null
	var gearing := CoreTypes.GearingState.new(said)
	var words := UI.vbox(2, [UI.paragraph("Your bicycle's gears", "", 1.3),
		UI.paragraph("As on your outdoor bike.", "SmallMuted", 1.4)])
	if gearing.is_assumed:
		words.add_child(UI.paragraph("Assumed until you set yours.", "SmallMuted", 1.4))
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


# --- The account and the data. ------------------------------------------------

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
	var before: Array = [UI.hbox(10, [dot, UI.expand(UI.paragraph(line, "", 1.3))])]
	var problem := Format.text(sync, "problem_text", Format.text(sync, "compare_problem_text"))
	if problem:
		var why := UI.paragraph(problem, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		before.append(why)
	if connected:
		var differences := Format.text(sync, "differences_text")
		var held_back := Format.text(sync, "held_back_text")
		if differences:
			var open := UI.button(differences, "Link", func() -> void: shell.open_differences())
			open.set_meta("focus_key", "settings differences")
			open.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			before.append(UI.margin(open, -6, 0, 0, 0))
		elif held_back:
			before.append(UI.paragraph(held_back, "SmallMuted", 1.4))
		var now := UI.button("Sync now", "", func() -> void: core.act("sync_now"))
		now.disabled = sync.get("is_busy", false)
		var leave := UI.button("Disconnect", "", func() -> void: core.act("disconnect_intervals"))
		before.append(UI.flow(10, [now, leave]))
	else:
		var athlete := TextField.new("Athlete id (intervals.icu > Settings, at the bottom)", _athlete, "athlete id")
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
		before.append_array([athlete, UI.vbox(6, [UI.label("API key (intervals.icu > Settings > Developer Settings)", "SmallMuted"),
			UI.hbox(10, [UI.expand(_key), show])]), connect_button])
	var after: Array = [UI.paragraph("Optional: mirrors rides, plan and profile.", "SmallMuted", 1.45)]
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


func _data() -> Control:
	var system := core.object("system")
	var folder := Format.text(system, "data_directory_path")
	var path := LineEdit.new()
	path.text = folder
	path.editable = false
	path.custom_minimum_size.y = Tokens.TARGET
	path.set_meta("focus_key", "data folder")
	var about := "Rides, plans, workouts, profile and chats"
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
