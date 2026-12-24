extends Node
## A stand-in for the core client with the same face, fed from files: the sample
## data of the mock-ups (`mockup`) or the core's golden examples
## (`golden:empty`, `golden:before the ride`, `golden:in the ride`,
## `golden:after the ride`). It answers the commands the interface sends well
## enough to walk through every screen, and replays a short recorded ride.
## It decides nothing: it is a puppet for development, tests and captures.
##
## Command line: `--scenario=NAME`, `--status=connecting|lost|version_mismatch`,
## `--ride` (start in a ride), `--world` (that ride has a world).

signal changed(area: String)
signal connection_changed(status: String)
signal event(service: String, event: Variant)
signal events_missed()

const DIR := "res://ui/dev/fixtures/"
const CONNECTIONS := {"connected": "connected", "silent": "connected, no signal",
	"searching": "not in reach yet", "lost": "lost, connecting again"}
const AREAS := ["calendar", "devices", "fitness", "launch", "library", "live_ride", "notices", "plan",
	"preparation", "proposals", "readings", "review", "ride", "ride_setup", "rider", "settings", "sync", "system",
	"worlds"]

## Every command sent, for tests.
var sent: Array[Dictionary] = []
## The next commands fail with this message.
var fail_with := ""
## What the next ride's end says went wrong.
var problems: Array = []
var status := "ready"

var _content := {}
var _revisions := {}
var _data := {}
var _replay_at := -1.0
var _replay_index := -1
var _replies: Array = []
var _chat: FixtureChat


func _init(scenario := "", with_status := "") -> void:
	var arguments := OS.get_cmdline_user_args()
	var riding := false
	var world := false
	for argument in arguments:
		if argument.begins_with("--scenario=") and scenario.is_empty():
			scenario = argument.trim_prefix("--scenario=")
		elif argument.begins_with("--status=") and with_status.is_empty():
			with_status = argument.trim_prefix("--status=")
		riding = riding or argument == "--ride"
		world = world or argument == "--world"
	status = with_status if with_status else "ready"
	_chat = FixtureChat.new(self)
	add_child(_chat)
	load_scenario(scenario if scenario else "mockup")
	set_process(false)
	if riding:
		start_ride(world)


static func read(file: String) -> Dictionary:
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(DIR + file))
	assert(parsed is Dictionary, "fixture unreadable: " + file)
	return parsed


func load_scenario(scenario: String) -> void:
	_data = read("mockup.json")
	_content = {}
	if scenario.begins_with("golden:"):
		var phase := scenario.trim_prefix("golden:")
		var golden := read("golden/states.json")
		for area in AREAS:
			var key := "%s, %s" % [area, phase]
			# A phase with no example of an area takes the ride's eve.
			if not golden.has(key):
				key = "%s, before the ride" % area
			if golden.has(key):
				_content[area] = golden[key].state[area]
	else:
		_content = _data.states.duplicate(true)
	for area in AREAS:
		_revisions[area] = 1 if _content.has(area) else 0


func _ready() -> void:
	_announce.call_deferred()


func _announce() -> void:
	connection_changed.emit(status)


func set_status(to: String) -> void:
	status = to
	connection_changed.emit(to)


## The stand-in for the coach, for tests to steer.
func chat() -> FixtureChat:
	return _chat


## What an area holds, for tests to change.
func object_of(area: String) -> Dictionary:
	return _content.get(area, {})


## As after a crash: a ride waits to be decided on.
func interrupt() -> void:
	set_area("launch", {"is_ready": true, "unfinished": [_data.unfinished]})


func services() -> PackedStringArray:
	return PackedStringArray(["chat"])


func tell(service: String, message: Variant) -> void:
	if service == "chat" and status == "ready":
		_chat.told(message)


func areas() -> PackedStringArray:
	return PackedStringArray(AREAS)


func state(area: String) -> Dictionary:
	if status == "connecting" or not _content.has(area):
		return {}
	var value: Variant = _content[area]
	return {area: value.duplicate(true) if value is Dictionary else value}


func revision(area: String) -> int:
	return _revisions.get(area, 0)


func set_area(area: String, content: Variant) -> void:
	_content[area] = content
	_revisions[area] = revision(area) + 1
	changed.emit(area)


class Reply extends RefCounted:
	signal done(result: Dictionary)


func send(command: Dictionary) -> Signal:
	sent.append(command)
	var reply := Reply.new()
	_replies.append(reply)
	_answer.call_deferred(reply, command)
	return reply.done


func _answer(reply: Reply, command: Dictionary) -> void:
	_replies.erase(reply)
	var result := {"ok": true, "answer": "done"}
	if status != "ready":
		result = {"ok": false, "failure": {"kind": "closed", "message": "The core is not connected.", "details": []}}
	elif fail_with:
		result = {"ok": false, "failure": {"kind": "not_now", "message": fail_with, "details": []}}
		fail_with = ""
	else:
		var name_of: String = command.keys()[0]
		_apply(name_of, command[name_of] if command[name_of] != null else {})
		# The answers that say something.
		if name_of == "release_trainer":
			result.answer = {"trainer_released": "The trainer is free."}
	reply.done.emit(result)


func _apply(name_of: String, arguments: Dictionary) -> void:
	match name_of:
		"open_ride":
			var ride: Variant = _data.reviews.get(str(arguments.id))
			if ride == null:
				ride = _just_saved(str(arguments.id))
			set_area("review", {"open": ride})
		"close_ride":
			set_area("review", {"open": null})
		"answer_publication":
			var review: Dictionary = _content.review.duplicate(true)
			if review.get("open"):
				review.open.publication = {"wanted": {"waiting": {"since_unix_ms": 1797957000000, "next_attempt_unix_ms": null, "problem": null}}}
				set_area("review", review)
		"choose":
			_choose(arguments.ride)
		"choose_place":
			_set_field("preparation", "place", arguments.place)
		"choose_power_source":
			_set_field("preparation", "power_source", arguments.source)
		"choose_intensity":
			_set_field("preparation", "intensity_percent", clampi(int(arguments.percent), 50, 150))
		"zoom":
			_zoom(arguments.zoom)
		"accept", "decline":
			_answer_proposal(str(arguments.id), "accepted" if name_of == "accept" else "declined")
		"undo":
			_undo_proposal(str(arguments.id))
		"carry_on", "save_unfinished", "discard_unfinished":
			var launch: Dictionary = _content.launch.duplicate(true)
			launch.unfinished = launch.unfinished.filter(
				func(r: Dictionary) -> bool: return str(r.directory) != str(arguments.directory))
			set_area("launch", launch)
		"answer_upload":
			var upload: Dictionary = _content.review.duplicate(true)
			if upload.get("open"):
				upload.open.asks_to_upload = false
				upload.open.upload_text = "Waiting to be sent to intervals.icu" if arguments.send else null
				set_area("review", upload)
		"search_devices", "stop_search":
			_set_field("devices", "search", "searching" if name_of == "search_devices" else "idle")
			_set_field("devices", "search_text", "Searching…" if name_of == "search_devices" else null)
		"use_device":
			_change_devices(func(devices: Dictionary) -> void:
				for device in devices.remembered:
					if str(device.address) == str(arguments.address):
						device.used_as = arguments.used_as)
		"remember_device":
			_change_devices(func(devices: Dictionary) -> void:
				for found in devices.nearby.duplicate():
					if str(found.address) == str(arguments.address):
						devices.nearby.erase(found)
						devices.remembered.append(device_card(found.address, found.name, found.kind, "searching", "nothing")))
		"forget_device":
			_change_devices(func(devices: Dictionary) -> void:
				devices.remembered = devices.remembered.filter(
					func(d: Dictionary) -> bool: return str(d.address) != str(arguments.address)))
		"connect_intervals", "disconnect_intervals":
			_set_field("sync", "account", "connected" if name_of == "connect_intervals" else "not_connected")
		"measure_data", "sync_now":
			pass
		"move_session", "skip_session", "restore_session":
			pass
		"show_month":
			_show_month(str(arguments.of))
		"release_trainer", "make_fit_file":
			pass
		"show_this_week":
			_show_month(str(object_of("calendar").today))
		"set_figure":
			_set_figure(arguments)
		"set_bike":
			_set_field("rider", "bike", arguments.bike)
		"start_ride":
			start_ride(false)
		"act":
			_act(arguments.action)
		"dismiss_notice":
			var notices: Dictionary = _content.notices.duplicate(true)
			notices.notices = notices.notices.filter(
				func(n: Dictionary) -> bool: return int(n.id) != int(arguments.id))
			set_area("notices", notices)
		"leave_ride":
			set_process(false)
			set_area("ride", "idle")


## The ride the recording ends with: the core would ask whether to send it.
func _just_saved(id: String) -> Dictionary:
	var ride: Dictionary = _data.reviews.values()[0].duplicate(true)
	ride.merge({"id": id, "upload": "not_sent", "upload_text": null, "asks_to_upload": true,
		"saved_text": "Saved on this computer · 18:41"}, true)
	return ride


func _show_month(of: String) -> void:
	var calendar := object_of("calendar").duplicate(true)
	var first := Dates.month_start(of)
	calendar.month = Format.month(first)
	calendar.month_before = Dates.month_start(first, -1)
	calendar.month_after = Dates.month_start(first, 1)
	set_area("calendar", calendar)


func _set_field(area: String, field: String, value: Variant) -> void:
	var content: Dictionary = _content.get(area, {}).duplicate(true)
	content[field] = value
	set_area(area, content)


func _zoom(step: String) -> void:
	var settings: Dictionary = _content.get("settings", {"items": []}).duplicate(true)
	for item in settings.items:
		if item.key == "interface.zoom":
			item.value = 100 if step == "reset" else int(item.value) + (10 if step == "in" else -10)
	set_area("settings", settings)


func set_setting(key: String, value: Variant) -> void:
	var settings: Dictionary = _content.get("settings", {"items": []}).duplicate(true)
	var found := false
	for item in settings.items:
		if item.key == key:
			item.value = value
			found = true
	if not found:
		settings.items.append({"key": key, "value": value})
	set_area("settings", settings)


func _choose(ride: Variant) -> void:
	var preparation: Dictionary = _content.get("preparation", {}).duplicate(true)
	if ride is String and ride == "free":
		preparation.ride = {"kind": "free", "title": "Free ride", "session": null, "planned_for": null,
			"planned_day": null, "workout": null}
	else:
		preparation.ride = _data.states.preparation.ride.duplicate(true)
	set_area("preparation", preparation)


func _answer_proposal(id: String, how: String) -> void:
	var proposals: Dictionary = _content.proposals.duplicate(true)
	for proposal in proposals.pending.duplicate():
		if str(proposal.id) == id:
			proposals.pending.erase(proposal)
			proposal.status = how
			proposal.status_text = "Applied." if how == "accepted" else "Declined. Nothing changed."
			proposal.can_undo = how == "accepted"
			proposals.recent.push_front(proposal)
	set_area("proposals", proposals)


func _undo_proposal(id: String) -> void:
	var proposals: Dictionary = _content.proposals.duplicate(true)
	for proposal in proposals.recent:
		if str(proposal.id) == id:
			proposal.can_undo = false
			proposal.undone_at_unix_ms = 1797957000000
			proposal.status_text = "Undone: it is as it was before."
	set_area("proposals", proposals)


func _set_figure(arguments: Dictionary) -> void:
	var rider: Dictionary = _content.rider.duplicate(true)
	var field: String = arguments.value.keys()[0]
	for figure in rider.figures:
		if figure.field == field:
			figure.current = {"from": arguments.from, "value": arguments.value}
	set_area("rider", rider)


## Starts the recorded ride at its first snapshot.
func _change_devices(change: Callable) -> void:
	var devices: Dictionary = _content.devices.duplicate(true)
	change.call(devices)
	set_area("devices", devices)


## A remembered device as the core describes one.
static func device_card(address: String, name_of: String, kind: String, connection: String,
		used_as: String, possible: Array = [], battery: Variant = null, problem: Variant = null) -> Dictionary:
	var labels := {"power": "Power reference and cadence", "trainer": "Trainer",
		"heart_rate": "Heart rate", "cadence": "Cadence", "nothing": "Not used"}
	var uses := possible if possible else ["nothing"]
	return {"address": address, "name": name_of, "kind": kind, "connection": connection,
		"connection_text": CONNECTIONS[connection], "problem": problem, "used_as": used_as,
		"used_as_text": labels[used_as], "uses": uses.map(func(use: String) -> Dictionary:
			return {"used_as": use, "label": labels[use]}),
		"possible_uses": uses, "capabilities": [], "is_simulated": false,
		"battery_percent": battery, "is_in_use": false}


## A devices page in one of the states worth showing.
func show_devices(state: String) -> void:
	var devices := {"remembered": [], "nearby": [], "search": "idle", "status": object_of("devices").get("status", [])}
	var found := [{"address": "D1", "name": "KICKR CORE 2", "kind": "Trainer", "signal_dbm": -58,
		"is_simulated": false}, {"address": "D4", "name": "TEMP 4F2A", "kind": "Temperature sensor",
		"signal_dbm": -71, "is_simulated": false}]
	var pedals := device_card("D2", "Assioma PRO RS", "Power meter", "connected", "power",
		["power", "cadence", "nothing"], 34)
	var strap := device_card("D3", "Polar H10", "Heart-rate strap", "connected", "heart_rate",
		["heart_rate", "nothing"], 64)
	var trainer := device_card("D1", "KICKR CORE 2", "Trainer", "connected", "trainer",
		["power", "trainer", "nothing"])
	match state:
		"searching":
			devices.search = "searching"
		"off":
			devices.search = {"failed": "Bluetooth is not available: no adapter found"}
		"found":
			devices.search = "searching"
			devices.nearby = found
		"connecting":
			for card in [pedals, strap, trainer]:
				card.connection = "searching"
			devices.remembered = [pedals, trainer, strap]
		"connected":
			devices.remembered = [pedals, trainer, strap]
			devices.nearby = [found[1]]
		"lost":
			pedals.connection = "lost"
			strap.connection = "silent"
			devices.remembered = [pedals, trainer, strap]
		"held":
			trainer.connection = "searching"
			trainer.problem = "device busy: KICKR CORE 2 (close other apps using it: phone, head unit, Zwift, Wahoo app)"
			devices.remembered = [pedals, trainer, strap]
	for card in devices.remembered:
		card.connection_text = CONNECTIONS[card.connection]
	devices.search_text = null
	if devices.search is Dictionary:
		devices.search_text = "Devices cannot be searched for: " + devices.search.failed
	elif devices.search == "searching":
		devices.search_text = "Searching…"
	set_area("devices", devices)
	# Only what is connected says something.
	var said := {"D2": [{"power_w": 172}, "172 W"], "D1": [{"power_w": 175}, "175 W"],
		"D3": [{"heart_rate": 128}, "128 bpm"]}
	var readings: Array = []
	for card in devices.remembered:
		if card.connection == "connected":
			readings.append({"address": card.address, "value": said[card.address][0], "text": said[card.address][1]})
	set_area("readings", {"devices": readings})


## The services it was asked to start again.
var restarted: Array[String] = []


func restart(service: String) -> void:
	restarted.append(service)
	var system := object_of("system").duplicate(true)
	system.unavailable = []
	set_area("system", system)


## The host says that the coach has stopped, as it does when its chat ends.
func coach_stops() -> void:
	var why := "The coach is unavailable: its chat stopped unexpectedly. Start it again, or close Coach and open it again."
	var system := object_of("system").duplicate(true)
	system.unavailable = [{"service": "chat", "called": "The coach",
		"why": "its chat stopped unexpectedly. Start it again, or close Coach and open it again", "text": why}]
	set_area("system", system)
	event.emit("chat", {"failed": {"kind": "not_running", "message": why, "remedy": "restart"}})


## The words the core puts beside a snapshot's progress and adherence, for the
## snapshots that are changed here.
static func _say(live: Dictionary) -> void:
	var progress := str(live.progress)
	var still: Variant = {"ready": ["Start pedalling", "The clock starts with your first strokes."],
		"paused": ["Paused", "The clock waits until you go on."],
		"paused_not_pedalling": ["Paused", "You stopped pedalling. Pedal to go on."],
		"paused_trainer_lost": ["Paused", "The trainer is lost. The clock waits for it."],
		"finished": ["Workout finished", "Save the ride, or discard it."]}.get(progress)
	live.standstill = {"title": still[0], "explanation": still[1]} if still else null
	live.is_paused = progress.begins_with("paused")
	var adherence: Variant = live.get("adherence")
	live.adherence_text = null
	if adherence is String:
		live.adherence_text = "on target"
	elif adherence is Dictionary:
		var side: String = adherence.keys()[0]
		live.adherence_text = "%d W %s" % [int(adherence[side]), side.trim_suffix("_w")]


func start_ride(with_world: bool, world_id := "larch_climb") -> void:
	var setup: Dictionary = _data.ride_setup.duplicate(true)
	if with_world:
		setup.world = world_id
	_content.ride_setup = {"ride": setup}
	_content.live_ride = {"ride": null}
	_revisions.ride_setup = revision("ride_setup") + 1
	changed.emit("ride_setup")
	_replay_index = -1
	_replay_at = 0.0
	show_snapshot(0)
	set_area("ride", "riding")
	set_process(true)


## Shows one snapshot of the recording and stays there.
func show_snapshot(index: int, overrides := {}) -> void:
	_replay_index = index % _data.replay.size()
	var live: Dictionary = _data.replay[_replay_index].live.duplicate(true)
	live.merge(overrides, true)
	_say(live)
	set_area("live_ride", {"ride": live})


func hold() -> void:
	set_process(false)


func _process(delta: float) -> void:
	_replay_at += delta
	var replay: Array = _data.replay
	var total: float = replay[-1].at_s + 0.2
	var at := fmod(_replay_at, total)
	var index := mini(int(at / 0.2), replay.size() - 1)
	if index != _replay_index:
		show_snapshot(index, {})


func _act(action: Variant) -> void:
	var live: Variant = _content.get("live_ride", {}).get("ride")
	if not live:
		return
	live = live.duplicate(true)
	var name_of: String = action if action is String else action.keys()[0]
	match name_of:
		"toggle_pause":
			live.progress = "riding" if live.progress != "riding" else "paused"
		"pause":
			live.progress = "paused"
		"resume", "start":
			live.progress = "riding"
		"harder":
			live.intensity_percent = int(live.intensity_percent) + int(action.harder)
		"save", "discard":
			set_process(false)
			var saved := name_of == "save"
			set_area("ride", {"over": {"title": "Ride saved" if saved else "Ride discarded",
				"nothing_kept": null, "trainer_warning": null,
				"ride": "01a29e96-a022-7c36-8dda-ffb0f1e0168c" if saved else null,
				"directory": "2026-12-23T16-00-00Z" if saved else null, "problems": problems,
				"trainer": {"released_by": "level-road"}}})
			return
	_say(live)
	set_process(live.progress == "riding")
	set_area("live_ride", {"ride": live})


## The chat service of the host, played: it takes the same commands and tells the
## same events. `script` says how the next message goes.
class FixtureChat extends Node:
	const ID := "01a29e96-9b40-7000-8000-00000000c001"
	const PROPOSAL := "01a29e96-9b40-7000-8000-00000000f002"
	## One that nobody was asked about.
	const FREE := "01a29e96-9b40-7000-8000-00000000f003"
	const ANSWER := "Yes. Your last hard session was **Monday**, so the sweet-spot work can wait a day without loss.\n\nI'd do it like this:\n- the sweet spot on Saturday\n- the long ride on Sunday, a little shorter since it follows a hard day"
	const NOTE := "Monday's 3 × 10 went as planned and your heart rate stayed steady across the efforts, so Friday goes to 3 × 12."
	const FAILURES := {
		"not_installed": "Claude Code is not installed on this computer. Install it, sign in, and try again.",
		"not_logged_in": "You are not signed in to Claude. Sign in to Claude with the button below.",
		"usage_limit": "You have reached the limit of your Claude subscription.",
		"no_model": "The chosen model cannot be used with your account.",
		"no_plan": "Your Claude account's plan does not allow this.",
		"service": "The coach cannot be reached. Look at your connection and try again.",
	}

	const REMEDIES := {"not_installed": "install", "not_logged_in": "sign_in", "usage_limit": "wait",
		"service": "try_again", "no_model": "choose_model", "no_plan": "check_account"}

	## Seconds between pieces; 0 answers at once.
	var delay := 0.05
	## "answer", "quiet" (nothing comes), "waiting" (a proposal waits), "free"
	## (the coach changes by itself), or a failure of FAILURES.
	var script_name := "answer"
	## What `check_status` finds: "ready" or a failure of FAILURES.
	var readiness := "ready"
	## Every command told, for tests.
	var commands: Array = []

	var _core: Node
	var _run := 0

	func _init(core: Node) -> void:
		_core = core

	func told(command: Variant) -> void:
		commands.append(command)
		var name_of: String = command if command is String else command.keys()[0]
		match name_of:
			"sign_in":
				_say.call_deferred({"sign_in_page": {"url": "https://claude.example/oauth?state=abc"}})
			"sign_in_code":
				if str(command.sign_in_code.code) == "right-code":
					readiness = "ready"
				_say.call_deferred({"sign_in_ended": {"cancelled": false}})
				told.call_deferred("check_status")
			"cancel_sign_in":
				_say.call_deferred({"sign_in_ended": {"cancelled": true}})
			"check_status":
				var found: Variant = {"ready": {"version": "2.1.357 (Claude Code)"}} if readiness == "ready" \
					else {"unavailable": _failure(readiness)}
				_say.call_deferred({"status": found})
			"list":
				_say.call_deferred({"conversations": [{"id": ID, "title": "This week",
					"started_at_unix_ms": 1797957000000, "backend_session": null}]})
			"open":
				_say.call_deferred({"opened": {"conversation": ID, "messages": [_message("coach", NOTE)]}})
			"new":
				_say.call_deferred({"opened": {"conversation": null, "messages": []}})
			"send":
				_answer(str(command.send.text))
			"preview":
				_say.call_deferred({"preview": _preview(str(command.preview.proposal))})
			"cancel":
				_run += 1
				_say({"turn_ended": {"conversation": ID, "outcome": "cancelled", "usage": null}})

	func _preview(id: String) -> Dictionary:
		var load_of := func(count: int, seconds: int, text: String, load_: int) -> Dictionary:
			return {"sessions": count, "duration": {"s": seconds, "text": text}, "load": load_,
				"text": "%d sessions · %s · load %d" % [count, text, load_]}
		var session := func(day: String, title: String, text: String, load_: int, change: String, from: Variant) -> Dictionary:
			return {"date": "2026-12-26", "day": day, "title": title, "duration": {"s": 3600, "text": text},
				"load": load_, "change": change, "change_text": "new" if change == "added" else change,
				"from_day": from}
		return {"proposal": id, "plan": null,
			"summary": ["Sessions already done stay as they are."],
			"weeks": [{"monday": "2026-12-21", "label": "Mon 21 Dec", "phase": "Base",
				"before": load_of.call(4, 26100, "7 h 15", 340), "after": load_of.call(4, 25200, "7 h 00", 325)}],
			"sessions": [session.call("Sat 26 Dec", "Sweet spot 3 × 12", "1 h 05", 72, "changed", "Fri 25 Dec"),
				session.call("Sun 27 Dec", "Long endurance", "2 h 30", 130, "changed", null)],
			"sessions_not_listed": 0, "not_listed_text": null}

	func _say(event: Dictionary) -> void:
		_core.event.emit("chat", event)

	func _failure(kind: String) -> Dictionary:
		var failure := {"kind": kind, "message": FAILURES[kind], "remedy": REMEDIES[kind]}
		if kind == "usage_limit":
			failure.retry_at_unix_ms = 1798010000000
		return failure

	func _message(speaker: String, text: String, proposals := []) -> Dictionary:
		return {"id": "m%d" % commands.size(), "speaker": speaker, "text": text,
			"proposals": proposals, "at_unix_ms": 1797957000000}

	func _answer(text: String) -> void:
		var run := _run
		var events: Array = [{"message": {"conversation": ID, "message": _message("rider", text)}}]
		var tool := func(name_of: String, call: String, label: String, done: bool) -> Dictionary:
			var body := {"conversation": ID, "call": call, "tool": name_of, "label": label}
			if done:
				body.failed = false
				if label == "Proposing a change (waiting for you)":
					body.label = "Proposed a change"
			else:
				body.done_label = "Proposed a change" if name_of == "propose" else label
			return {"tool_finished" if done else "tool_started": body}
		if script_name in FAILURES:
			events.append({"message": {"conversation": ID, "message": _message("app", FAILURES[script_name])}})
			events.append({"failed": _failure(script_name)})
			events.append({"turn_ended": {"conversation": ID, "outcome": "failed", "usage": null}})
		elif script_name != "quiet":
			events.append(tool.call("get_calendar", "c1", "Reading your calendar", false))
			events.append(tool.call("get_calendar", "c1", "Reading your calendar", true))
			var words := ANSWER.split(" ")
			for i in words.size():
				events.append({"text": {"conversation": ID, "text": words[i] + (" " if i < words.size() - 1 else "")}})
			events.append(tool.call("propose", "p1", "Proposing a change (waiting for you)", false))
			if script_name == "free":
				events.append(func() -> void: _apply_freely())
			if script_name != "waiting":
				events.append(tool.call("propose", "p1", "Proposing a change (waiting for you)", true))
				events.append({"message": {"conversation": ID, "message": _message("coach", ANSWER, [FREE if script_name == "free" else PROPOSAL])}})
				events.append({"turn_ended": {"conversation": ID, "outcome": "answered", "usage": null}})
		for piece in events:
			if delay > 0.0:
				await get_tree().create_timer(delay).timeout
			if run != _run:
				return
			if piece is Callable:
				piece.call()
			else:
				_say(piece)

	## A change carried out the moment it was made: it was never waiting.
	func _apply_freely() -> void:
		var proposals: Dictionary = _core._content.proposals.duplicate(true)
		for proposal in proposals.pending:
			if str(proposal.id) == PROPOSAL:
				var done: Dictionary = proposal.duplicate(true)
				done.merge({"id": FREE, "status": "accepted", "status_text": "Done by your coach.", "topics": ["calendar"],
					"can_undo": true, "applied_without_asking": true,
					"changes": ["Fri 25 Dec: Sweet spot 3 × 10 moves to Saturday"],
					"lines": [{"date": "2026-12-25", "day": "Fri 25 Dec", "text": "Sweet spot 3 × 10 moves to Saturday"}]}, true)
				proposals.recent.push_front(done)
				_say({"applied": {"proposal": FREE, "changes": done.changes,
					"message": "Your coach made this change without asking. You can undo it."}})
		# The one of the mock-up is not this story's.
		proposals.pending = proposals.pending.filter(func(p: Dictionary) -> bool: return str(p.id) != PROPOSAL)
		_core.set_area("proposals", proposals)
