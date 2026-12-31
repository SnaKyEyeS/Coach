extends TestCase
## The Devices screen as the core words it, on what a real core said, and the
## buttons made from its offers. That the commands do what they say is tried
## against the real host: `real/test_devices.gd`.


func _on(scene: String) -> Stage:
	close()
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", ReplayCore.new(scene))
	add_child(_stage)
	await _stage.frames(4)
	_stage.shell.go("devices")
	await _stage.frames(5)
	return _stage


func _replay(stage: Stage) -> ReplayCore:
	return stage.core.backend as ReplayCore


func _say(stage: Stage, state: String) -> void:
	_replay(stage).set_area("devices", DeviceStates.of(state))
	await stage.frames(5)


func _button(stage: Stage, focus_key: String) -> Button:
	for node in stage.shell.screen.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key and (node as Button).is_visible_in_tree():
			return node
	return null


func _press(stage: Stage, focus_key: String) -> void:
	var button := _button(stage, focus_key)
	check(button != null and not button.disabled, "it can be pressed: " + focus_key)
	if button:
		button.pressed.emit()
	await stage.frames(5)


func test_an_empty_directory_offers_a_search() -> void:
	var stage := await _on("empty")
	check(stage.texts().contains("Wake trainer, pedals and strap"), "nothing remembered")
	check(_button(stage, "search") != null, "the search")
	equal(_replay(stage).sent, [{"search_devices": null}], "which begins by itself")


## A search that was asked for may not be shown yet when the page is left, and one
## that is not asked yet is not asked any more.
func test_leaving_the_page_always_ends_the_search() -> void:
	var stage := await _on("empty")
	stage.shell.go("home")
	await stage.frames(5)
	equal(_replay(stage).sent, [{"search_devices": null}, {"stop_search": null}], "ended, though not shown")
	_replay(stage).sent.clear()
	stage.shell.go("devices")
	stage.shell.go("home")
	await stage.frames(5)
	equal(_replay(stage).sent, [{"stop_search": null}], "and none begun behind it")


func test_what_is_remembered_is_shown_in_the_core_s_words() -> void:
	var stage := await _on("home")
	var said := stage.texts()
	var devices := CoreTypes.devices(stage.core)
	for device in devices.remembered:
		for words: String in [device.name, device.kind_text, device.connection_text, device.capabilities_text]:
			check(said.contains(words), "said: " + words)
		for offer in device.offers + device.use_offers:
			var button := _button(stage, OfferBar.key_of(offer, device.address))
			check(button != null and button.text == offer.label, "a button: " + offer.label)
			if button:
				equal(button.disabled, offer.refused_text != null, "refused or not: " + offer.label)
			if offer.about_text != null:
				check(said.contains(str(offer.about_text)), "its sentence")
	for entry in devices.bar:
		check(said.contains(entry.text), "the bar says " + entry.text)


func test_an_offer_sends_its_command_as_it_is() -> void:
	var stage := await _on("home")
	var devices := CoreTypes.devices(stage.core)
	var pedals := devices.remembered[1]
	_replay(stage).sent.clear()
	for offer in pedals.use_offers + pedals.offers:
		if offer.is_chosen or offer.command == null:
			continue
		await _press(stage, OfferBar.key_of(offer, pedals.address))
		equal(_replay(stage).sent.back(), offer.command, "sent: " + offer.label)
	var count := _replay(stage).sent.size()
	for offer in pedals.use_offers:
		if offer.is_chosen:
			await _press(stage, OfferBar.key_of(offer, pedals.address))
	equal(_replay(stage).sent.size(), count, "what holds already is not sent again")


func test_a_name_is_asked_for_before_it_is_given() -> void:
	var stage := await _on("home")
	var address := CoreTypes.devices(stage.core).remembered[0].address
	_replay(stage).sent.clear()
	await _press(stage, "rename " + address)
	equal(_replay(stage).sent, [], "nothing yet")
	var field: LineEdit
	for node in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == "name " + address:
			field = node
	check(field != null and field.has_focus(), "a field for it, with the keyboard")
	if field:
		field.text = "My trainer"
		field.text_submitted.emit(field.text)
		await stage.frames(5)
	equal(_replay(stage).sent, [{"name_device": {"address": address, "name": "My trainer"}}], "given")


func test_an_offer_to_be_confirmed_asks_first() -> void:
	var stage := await _on("home")
	var devices := DeviceStates.of("found")
	devices.nearby[0].offers[0].confirm_text = "Really take it?"
	_replay(stage).set_area("devices", devices)
	await stage.frames(5)
	_replay(stage).sent.clear()
	await _press(stage, "remember D1")
	check(stage.texts().contains("Really take it?") and _replay(stage).sent.is_empty(), "asked, not sent")
	# The page is made anew under the question: it stays.
	_replay(stage).set_area("devices", devices)
	await stage.frames(5)
	await _press(stage, "no remember D1")
	check(not stage.texts().contains("Really take it?") and _replay(stage).sent.is_empty(), "not sent")
	await _press(stage, "remember D1")
	await _press(stage, "yes remember D1")
	equal(_replay(stage).sent, [{"remember_device": {"address": "D1"}}], "sent once")


func test_what_is_found_and_what_is_wrong_is_said() -> void:
	var stage := await _on("home")
	await _say(stage, "found")
	check(stage.texts().contains("KICKR CORE 2") and stage.texts().contains("-58 dBm"), "found, with its signal")
	check(_button(stage, "remember D1") != null and _button(stage, "search").text == "Stop searching", "its offers")
	await _say(stage, "off")
	check(stage.texts().contains("no adapter found") and stage.texts().contains("Bluetooth is on"), "a failed search")
	await _say(stage, "held")
	check(stage.texts().contains("Device busy") and stage.texts().contains("not in reach yet"), "why not")


func test_readings_change_without_a_new_page() -> void:
	var stage := await _on("home")
	var address := CoreTypes.devices(stage.core).remembered[1].address
	var forget := _button(stage, "forget " + address)
	_replay(stage).set_area("readings", {"devices": [{"address": address, "value": {"power_w": 201},
		"text": "201 W"}]})
	await stage.frames(5)
	check(stage.texts().contains("201 W"), "the new reading is shown")
	check(is_instance_valid(forget) and forget.is_inside_tree(), "on the same page")


func test_nothing_is_claimed_without_the_core() -> void:
	var stage := await _on("home")
	var address := CoreTypes.devices(stage.core).remembered[1].address
	_replay(stage).set_area("readings", {"devices": [{"address": address, "value": {"power_w": 201},
		"text": "201 W"}]})
	await stage.frames(3)
	for status in ["lost", "ended", "silent"]:
		_replay(stage).connection_changed.emit(status)
		await stage.frames(8)
		check(not stage.texts().contains("201 W"), status + ": no reading")
		check(not stage.texts().contains("· connected"), status + ": no connection claimed")
		for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
			if str(button.get_meta("focus_key", "")).begins_with("forget "):
				check(button.disabled, status + ": nothing can be asked")
		var full := stage.shell.find_children("*", "Control", true, false).filter(
			func(c: Node) -> bool: return c is DeviceStatus.Dot and not (c as DeviceStatus.Dot).hollow and (c as CanvasItem).is_visible_in_tree())
		equal(full.size(), 0, status + ": no full dot")


## A device that connects and sends nothing: the core's sentence on its card, and
## its alert over the ride, word for word.
func test_a_silent_device_is_said_in_the_core_s_words() -> void:
	var sentence := "Connected, but no heart rate. Wet the strap; accept any pairing request."
	var stage := await _on("empty")
	var devices := DeviceStates.of("lost")
	devices.remembered[2].problem_text = sentence
	_replay(stage).set_area("devices", devices)
	await stage.frames(5)
	check(stage.texts().contains(sentence), "on the card")
	close()
	var riding := await open()
	riding.fixture.start_ride(false)
	riding.fixture.hold()
	riding.fixture.show_snapshot(0, {"alerts": [{"title": "No heart rate", "explanation": sentence, "text": "No heart rate. " + sentence}]})
	await riding.frames(6)
	check(riding.texts().contains("No heart rate. " + sentence), "over the ride")
