extends RealCase
## The Devices screen over the real core on simulated devices: what its buttons
## are offered to do is done.


func _devices() -> CoreTypes.DevicesState:
	return CoreTypes.devices(_stage.core)


func _remembered(name_of: String) -> CoreTypes.DeviceCard:
	for device in _devices().remembered:
		if device.name == name_of:
			return device
	return null


func _nearby_addresses() -> Array:
	return _devices().nearby.map(func(d: CoreTypes.NearbyDevice) -> String: return d.address)


func _press(focus_key: String) -> void:
	if not await until(func() -> bool:
			var found := button_of(focus_key)
			return found != null and not found.disabled, "offered: " + focus_key, 20.0):
		return
	button_of(focus_key).pressed.emit()
	await _stage.frames(5)


func test_search_use_rename_release_and_forget() -> void:
	var stage := await open_real("devices")
	stage.shell.go("devices")
	await until(func() -> bool: return _devices().search_state == "searching", "a search begins by itself", 10.0)
	await _press("search")
	await until(func() -> bool: return _devices().search_state == "idle", "stopped", 10.0)
	await _press("search")
	await until(func() -> bool: return _devices().nearby.size() >= 3, "three found", 40.0)

	for address: String in _nearby_addresses():
		await _press("remember " + address)
	if not await until(func() -> bool:
			return _devices().remembered.size() == 3 and _devices().remembered.all(
				func(d: CoreTypes.DeviceCard) -> bool: return d.connection == "connected"), "taken and connected", 40.0):
		return

	# What it is used for: another of the offered uses, and back.
	var pedals := _remembered("SIM Pedals")
	var was := pedals.used_as
	var other: CoreTypes.Offer
	for offer in pedals.use_offers:
		if not offer.is_chosen and offer.refused_text == null:
			other = offer
			break
	check(other != null, "another use is offered")
	await _press(OfferBar.key_of(other, pedals.address))
	await until(func() -> bool: return _remembered("SIM Pedals").used_as != was, "used otherwise", 10.0)

	await _press("rename " + pedals.address)
	var field: LineEdit
	for node in stage.shell.find_children("*", "LineEdit", true, false):
		if str(node.get_meta("focus_key", "")) == "name " + pedals.address:
			field = node
	if field:
		field.text = "Left pedal"
		field.text_submitted.emit(field.text)
	await until(func() -> bool: return _remembered("Left pedal") != null and says("Left pedal"), "renamed", 10.0)

	var trainer := _remembered("SIM Trainer")
	await _press("release " + trainer.address)
	await until(func() -> bool: return not (stage.shell.screen.get("_released") as Dictionary).is_empty(),
		"answered", 20.0)
	for answer: String in (stage.shell.screen.get("_released") as Dictionary).values():
		check(not answer.is_empty() and says(answer), "the answer's sentence: " + answer)

	await _press("forget " + pedals.address)
	await until(func() -> bool: return _devices().remembered.size() == 2, "forgotten", 10.0)
