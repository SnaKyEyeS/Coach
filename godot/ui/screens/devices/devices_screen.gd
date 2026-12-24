extends Screen
## The devices that are remembered, what each is used for and how it is, and what
## a search finds nearby. Reads `devices`, `readings` (what each says, drawn into
## its row without making the page anew) and `settings` (whose power counts).
## What can be done, and every word for it, is the core's offers. It searches
## while it is shown. Provisional: the mock-up is not yet reviewed.

## Widths of the columns "Used as", "Now", "Battery" and the last, when wide.
const COLUMNS := [260, 130, 120]
const POWER_SOURCE := "ride.power_source"

## The reading of each shown device, by address.
var _live := {}
## What the core answered to releasing a trainer, by address.
var _released := {}
## The questions that are open before an offer is sent.
var _asking := {}
## The address of the device that is being renamed; "" if none.
var _renaming := ""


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


func _on_changed(area: String) -> void:
	if area == "readings":
		_read()
	else:
		super(area)


func _search() -> void:
	if core.status() == "ready" and not _searching():
		core.act("search_devices")


func _searching() -> bool:
	var devices := CoreTypes.devices(core)
	return devices != null and devices.search_state == CoreTypes.SearchState.SEARCHING


func compose() -> Control:
	_live = {}
	var devices := CoreTypes.devices(core)
	if devices == null:
		return UI.margin(UI.label("Waiting for the devices…", "Muted"), 24, 24)
	var close := UI.icon_button("×", "Close", func() -> void: shell.go("home"), 22)
	var head := UI.hbox(12, [UI.expand(UI.label("Devices", "H2")), UI.label("Esc", "SmallMuted"), close])
	var parts: Array = [head, _remembered(devices), _nearby(devices), _power_source()]
	var card := UI.panel("Card", UI.vbox(18, parts))
	card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var margin := UI.margin(card, 24, 24)
	# Not wider than the mock-up's, at the left.
	margin.custom_minimum_size.x = minf(size.x, 1090.0)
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
		cell.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		row.add_child(cell)
	return row


func _remembered(devices: CoreTypes.DevicesState) -> Control:
	var rows: Array = []
	var remembered := devices.remembered
	if remembered.is_empty():
		rows.append(UI.paragraph("No device is remembered yet. Wake your trainer, turn the pedals and put the strap on, then take each into use from the list below.", "Muted"))
	elif layout_key() == "wide":
		var labels: Array = []
		for text in ["Used as", "Now", "Battery"]:
			labels.append(UI.label(text, "SmallMuted"))
		rows.append(_columns(UI.label("Remembered", "SmallMuted"), labels))
	for device in remembered:
		rows.append(UI.rule())
		rows.append(_device(device))
	return UI.vbox(10, rows)


func _device(device: CoreTypes.DeviceCard) -> Control:
	var address := device.address
	var live := shell.is_ready_for_commands()
	# Without the core nothing is known of how a device is.
	var connection: Variant = device.connection if live else null
	var words := UI.vbox(2, [UI.label(device.name), UI.label(
		_about(device.kind_text, device.connection_text if live else "", device.is_simulated), "SmallMuted")])
	if device.capabilities_text:
		words.add_child(UI.label(device.capabilities_text, "SmallMuted"))
	var dot := DeviceStatus.dot_of(connection, 10)
	var name_cell := UI.hbox(12, [dot, UI.expand(words)])
	if device.problem_text != null:
		var why := UI.paragraph(str(device.problem_text), "SmallMuted", 1.4)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(why)
	var offers := OfferBar.new(device.offers, core, address, _asking, live, _heard.bind(address))
	offers.wanted.connect(func(action: String) -> void:
		if action == CoreTypes.Action.RENAME:
			_renaming = address
			queue_refresh())
	words.add_child(offers)
	if _renaming == address:
		words.add_child(_rename(address, device.name))
	if _released.has(address):
		words.add_child(UI.paragraph(_released[address], "", 1.4))

	var uses := OfferBar.new(device.use_offers, core, address, _asking, live)
	var now := UI.label("", "H2")
	_live[address] = [now, connection]
	var battery: Variant = device.battery_percent if live else null
	var charge := UI.label(Format.whole(battery, "%") if battery != null else "–", "Muted")
	# A battery getting low is said in the core's words, which have the number.
	if live and device.battery_low_text != null:
		charge.text = str(device.battery_low_text)
		charge.add_theme_color_override("font_color", Tokens.c("warning"))
	return _columns(name_cell, [uses, now, charge])


## A new name for a device: the core's offer says that one is needed.
func _rename(address: String, name_now: String) -> Control:
	var field := TextField.new("New name", name_now, "name " + address)
	field.committed.connect(func(text: String) -> void:
		_renaming = ""
		core.act("name_device", {"address": address, "name": text if text else null})
		queue_refresh())
	var cancel := UI.button("Cancel", "", func() -> void:
		_renaming = ""
		queue_refresh())
	cancel.set_meta("focus_key", "no name " + address)
	cancel.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	field.edit.ready.connect(func() -> void: field.edit.grab_focus())
	return UI.vbox(6, [field, cancel])


func _heard(action: String, result: Dictionary, address: String) -> void:
	if action != CoreTypes.Action.RELEASE:
		return
	_released.erase(address)
	var answer: Variant = result.get("answer")
	if result.get("ok", false) and answer is Dictionary:
		_released[address] = str((answer as Dictionary).get("trainer_released", ""))
	queue_refresh()


## The line under a device's name. A made-up device is said to be one.
func _about(kind: String, connection: String, is_simulated: bool) -> String:
	var parts := PackedStringArray([kind])
	if connection:
		parts.append(connection)
	if is_simulated:
		parts.append("simulated")
	return " · ".join(parts)


## What each device says now, which changes every second.
func _read() -> void:
	var said := {}
	var readings := CoreTypes.readings(core)
	if readings != null:
		for reading in readings.devices:
			said[reading.address] = reading.text
	for address: String in _live:
		var label: Label = _live[address][0]
		var connection: Variant = _live[address][1]
		if connection == null:
			label.text = "–"
		else:
			label.text = said.get(address, "–" if connection == "connected" else "No signal")


func _nearby(devices: CoreTypes.DevicesState) -> Control:
	var searching := devices.search_state == CoreTypes.SearchState.SEARCHING
	var failed := devices.search_state == CoreTypes.SearchState.FAILED
	var head := "Found nearby" if devices.remembered.is_empty() else "Also found nearby"
	var search := OfferBar.new(devices.offers, core, "", _asking, shell.is_ready_for_commands())
	# One key for searching and for stopping: the keyboard stays on the button.
	for button: Button in search.find_children("*", "Button", true, false):
		button.set_meta("focus_key", "search")
	var rows: Array = [UI.hbox(12, [UI.expand(UI.caps(head)), search])]
	if devices.search_text != null:
		var said := UI.paragraph(str(devices.search_text), "Muted" if not failed else "", 1.45)
		if failed:
			said.add_theme_color_override("font_color", Tokens.c("warning"))
		rows.append(said)
	var nearby := devices.nearby
	if failed:
		rows.append(UI.paragraph("Check that this computer has Bluetooth and that it is switched on in the system's settings, then search again.", "Muted"))
	elif nearby.is_empty():
		rows.append(UI.paragraph("Nothing else found so far." if searching else "Nothing else found. A device is seen only while it is awake and connected to nothing else: pedal, wear the strap, and close other apps that use it.", "Muted"))
	for found in nearby:
		var about := _about(found.kind_text, "", found.is_simulated)
		if found.signal_dbm != null:
			about += " · signal %s dBm" % Format.whole(found.signal_dbm)
		var take := OfferBar.new(found.offers, core, found.address, _asking, shell.is_ready_for_commands())
		take.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		rows.append(UI.rule())
		rows.append(UI.hbox(12, [UI.expand(UI.vbox(2, [UI.label(found.name), UI.label(about, "SmallMuted")])), take]))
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
