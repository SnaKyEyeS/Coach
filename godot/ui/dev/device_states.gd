class_name DeviceStates
## The `devices` area in states that no recording holds (a search that found
## something, one that failed, a device that is lost or held), made from a golden
## example, for the tests and the captures of the Devices screen.

const GOLDEN := "res://ui/dev/fixtures/golden/states.json"
const MOCKUP := "res://ui/dev/fixtures/mockup.json"


static func of(state: String) -> Dictionary:
	var golden: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(GOLDEN))
	var devices: Dictionary = golden["devices, before the ride"].state.devices
	devices.search_state = "idle"
	devices.search = "idle"
	devices.search_text = null
	devices.offers = [_offer("search", "Search again", "search_devices")]
	match state:
		"found":
			_searching(devices)
			devices.remembered = []
			devices.nearby = [_found("D1", "KICKR CORE 2", "Trainer", -58),
				_found("D4", "TEMP 4F2A", "Temperature sensor", -71)]
		"off":
			devices.search_state = "failed"
			devices.search = {"failed": "no adapter found"}
			devices.search_text = "Devices cannot be searched for: Bluetooth is not available: no adapter found."
		"lost":
			_set_connection(devices.remembered[1], "lost", "lost")
			_set_connection(devices.remembered[2], "silent", "no signal")
		"battery_low":
			# As `make_fixtures.py` words it for the pedals.
			var mockup: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(MOCKUP))
			devices.remembered[1].battery_percent = mockup.battery_low[1].battery_percent
			devices.remembered[1].battery_low_text = mockup.battery_low[1].battery_low_text
		"held":
			_set_connection(devices.remembered[0], "searching", "not in reach yet")
			devices.remembered[0].problem_text = "Device busy: close other apps using it (phone, head unit, Zwift, Wahoo app)."
			devices.remembered[0].problem = devices.remembered[0].problem_text
	return devices


static func _searching(devices: Dictionary) -> void:
	devices.search_state = "searching"
	devices.search = "searching"
	devices.search_text = "Searching…"
	devices.offers = [_offer("stop_search", "Stop searching", {"stop_search": null})]


static func _set_connection(device: Dictionary, connection: String, words: String) -> void:
	device.connection = connection
	device.connection_text = words
	device.about_text = "%s · %s%s" % [device.kind_text, words, " · simulated" if device.is_simulated else ""]


static func _found(address: String, name: String, kind: String, signal_dbm: int) -> Dictionary:
	return {"address": address, "name": name, "kind": kind, "kind_text": kind, "signal_dbm": signal_dbm,
		"about_text": "%s · signal %d dBm" % [kind, signal_dbm],
		"is_simulated": false, "offers": [_offer("remember", "Use it", {"remember_device": {"address": address}})]}


static func _offer(action: String, label: String, command: Variant) -> Dictionary:
	return {"action": action, "label": label, "command": command, "refused_text": null, "confirm_text": null,
		"about_text": null, "is_advised": false, "is_chosen": false}
