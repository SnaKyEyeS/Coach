extends Screen
## The devices that are remembered, what each is used for and how it is, and what
## a search finds nearby. Reads `devices`, `readings` (what each says, drawn into
## its row without making the page anew) and `settings` (whose power counts).
## It searches while it is shown. Provisional: the mock-up is not yet reviewed.

## Widths of the columns "Used as", "Now", "Battery" and the last, when wide.
const COLUMNS := [260, 130, 70, 90]
const POWER_SOURCE := "ride.power_source"

## The reading of each shown device, by address.
var _live := {}
var _menus: Array[OptionButton] = []
## What the core answered to releasing a trainer, by address.
var _released := {}


func watched() -> Array[String]:
	return ["devices", "settings"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.ONE_COLUMN else "wide"


func escape() -> void:
	shell.go("home")


func _ready() -> void:
	super()
	_search.call_deferred()


func _exit_tree() -> void:
	if _searching() and core.status() == "ready":
		core.act("stop_search")


## A rebuild would take an open list away from under the pointer.
func refresh() -> void:
	for menu in _menus:
		if is_instance_valid(menu) and menu.get_popup().visible:
			_pending = false
			return
	super()


func _on_changed(area: String) -> void:
	if area == "readings":
		_read()
	else:
		super(area)


func _search() -> void:
	if core.status() == "ready" and not _searching():
		core.act("search_devices")


func _searching() -> bool:
	return str(core.object("devices").get("search", "")) == "searching"


func compose() -> Control:
	_live = {}
	_menus = []
	var devices := core.object("devices")
	if devices.is_empty():
		return UI.margin(UI.label("Waiting for the devices…", "Muted"), 24, 24)
	var close := UI.icon_button("×", "Close", func() -> void: shell.go("home"), 22)
	var head := UI.hbox(12, [UI.expand(UI.label("Devices", "H2")), UI.label("Esc", "SmallMuted"), close])
	var parts: Array = [head, _remembered(devices), _nearby(devices), _power_source()]
	var card := UI.panel("Card", UI.vbox(18, parts))
	card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var margin := UI.margin(card, 24, 24)
	# Not wider than the mock-up's, at the left.
	margin.custom_minimum_size.x = minf(size.x, 1090.0)
	margin.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	var scroll := UI.scroll(margin)
	margin.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	scroll.set_meta("scroll_key", "page")
	_read()
	return scroll


func _columns(first: Control, rest: Array) -> Control:
	if layout_key() == "narrow":
		return UI.vbox(8, [first, UI.flow(12, rest)])
	var row := UI.hbox(16, [UI.expand(first)])
	for i in rest.size():
		var cell: Control = rest[i]
		cell.custom_minimum_size.x = COLUMNS[i]
		cell.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(cell)
	return row


func _remembered(devices: Dictionary) -> Control:
	var rows: Array = []
	if devices.get("remembered", []).is_empty():
		rows.append(UI.paragraph("No device is remembered yet. Wake your trainer, turn the pedals and put the strap on, then press \"Use it\" next to each below.", "Muted"))
	elif layout_key() == "wide":
		var labels: Array = []
		for text in ["Used as", "Now", "Battery", ""]:
			labels.append(UI.label(text, "SmallMuted"))
		rows.append(_columns(UI.label("Remembered", "SmallMuted"), labels))
	for device in devices.get("remembered", []):
		rows.append(UI.rule())
		rows.append(_device(device))
	return UI.vbox(10, rows)


func _device(device: Dictionary) -> Control:
	var address := str(device.address)
	# Without the core nothing is known of how a device is.
	var connection: Variant = device.connection if shell.is_ready_for_commands() else null
	var words := UI.vbox(2, [UI.label(str(device.name)), UI.label(_about(device.kind,
		Format.text(device, "connection_text") if connection != null else "", device), "SmallMuted")])
	var dot := DeviceStatus.dot_of(connection, 10)
	var name_cell := UI.hbox(12, [dot, UI.expand(words)])
	var problem := Format.text(device, "problem")
	if problem:
		var why := UI.paragraph(problem, "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(why)

	var release: Variant = device.get("release")
	if release is Dictionary and shell.is_ready_for_commands():
		var button := UI.button(str(release.label), "", func() -> void: _release(address))
		button.set_meta("focus_key", "release " + address)
		button.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		var about := UI.paragraph(str(release.text), "SmallMuted", 1.4)
		if release.get("is_advised", false):
			about.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(about)
		words.add_child(button)
	if _released.has(address):
		words.add_child(UI.paragraph(_released[address], "", 1.4))

	var menu := OptionButton.new()
	menu.custom_minimum_size.y = Tokens.TARGET
	menu.fit_to_longest_item = false
	menu.set_meta("focus_key", "use of " + address)
	var possible: Array = device.get("uses", [])
	for use in possible:
		menu.add_item(str(use.label))
		menu.set_item_metadata(-1, use.used_as)
		if use.used_as == device.used_as:
			menu.select(menu.item_count - 1)
	if menu.selected < 0:
		menu.text = str(device.used_as_text)
	menu.disabled = possible.size() < 2
	menu.item_selected.connect(func(index: int) -> void:
		core.act("use_device", {"address": address, "used_as": menu.get_item_metadata(index)}))
	menu.get_popup().popup_hide.connect(queue_refresh)
	_menus.append(menu)

	var now := UI.label("", "H2")
	_live[address] = [now, connection]
	var battery: Variant = device.get("battery_percent") if connection != null else null
	var forget := UI.button("Forget", "", func() -> void: core.act("forget_device", {"address": address}))
	forget.set_meta("focus_key", "forget " + address)
	forget.disabled = device.get("is_in_use", false)
	if forget.disabled:
		words.add_child(UI.label("In use by the ride", "SmallMuted"))
	return _columns(name_cell, [menu, now,
		UI.label(Format.whole(battery, "%") if battery != null else "–", "Muted"), forget])


func _release(address: String) -> void:
	_released.erase(address)
	var result: Dictionary = await core.act("release_trainer", {"address": address})
	var answer: Variant = result.get("answer")
	if result.get("ok", false) and answer is Dictionary:
		_released[address] = str(answer.get("trainer_released", ""))
		queue_refresh()


## The line under a device's name. A made-up device is said to be one.
func _about(kind: Variant, connection: String, device: Dictionary) -> String:
	var parts := PackedStringArray([str(kind)])
	if connection:
		parts.append(connection)
	if device.get("is_simulated", false):
		parts.append("simulated")
	return " · ".join(parts)


## What each device says now, which changes every second.
func _read() -> void:
	var said := {}
	for reading in core.object("readings").get("devices", []):
		said[str(reading.address)] = str(reading.text)
	for address in _live:
		var label: Label = _live[address][0]
		var connection: Variant = _live[address][1]
		if connection == null:
			label.text = "–"
		else:
			label.text = said.get(address, "–" if connection == "connected" else "No signal")


func _nearby(devices: Dictionary) -> Control:
	var search: Variant = devices.get("search", "idle")
	var searching := str(search) == "searching"
	var again := UI.button("Stop searching" if searching else "Search again", "",
		func() -> void: core.act("stop_search" if searching else "search_devices"))
	again.set_meta("focus_key", "search")
	var head := "Found nearby" if devices.get("remembered", []).is_empty() else "Also found nearby"
	var rows: Array = [UI.hbox(12, [UI.expand(UI.caps(head)), again])]
	var said := Format.text(devices, "search_text")
	if search is Dictionary and search.has("failed"):
		var failed := UI.paragraph(said, "", 1.45)
		failed.add_theme_color_override("font_color", Tokens.c("warning"))
		rows.append(failed)
		rows.append(UI.paragraph("Check that this computer has Bluetooth and that it is switched on in the system's settings, then search again.", "Muted"))
	elif said:
		rows.append(UI.label(said, "Muted"))
	var nearby: Array = devices.get("nearby", [])
	if nearby.is_empty() and not search is Dictionary:
		rows.append(UI.paragraph("Nothing else found so far." if searching else "Nothing else found. A device is seen only while it is awake and connected to nothing else: pedal, wear the strap, and close other apps that use it.", "Muted"))
	for found in nearby:
		var address := str(found.address)
		var about := _about(found.kind, "", found)
		if found.get("signal_dbm") != null:
			about += " · signal %s dBm" % Format.whole(found.signal_dbm)
		var use := UI.button("Use it", "", func() -> void: core.act("remember_device", {"address": address}))
		use.set_meta("focus_key", "use " + address)
		use.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		rows.append(UI.rule())
		rows.append(UI.hbox(12, [UI.expand(UI.vbox(2, [UI.label(str(found.name)), UI.label(about, "SmallMuted")])), use]))
	return UI.vbox(8, rows)


## Whose power the targets are held to, by the core's setting.
func _power_source() -> Control:
	for item in core.object("settings").get("items", []):
		if str(item.key) == POWER_SOURCE:
			var options: Array = []
			for option in item.form.choice:
				options.append([str(option.value), str(option.label)])
			var choice := Segmented.new(options, str(item.value))
			choice.chosen.connect(func(value: String) -> void:
				core.act("set_setting", {"key": POWER_SOURCE, "value": value}))
			return UI.flow(16, [UI.vbox(2, [UI.label(str(item.label)), UI.label(str(item.help), "SmallMuted")]), choice])
	return null
