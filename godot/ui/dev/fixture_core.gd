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

const DIR := "res://ui/dev/fixtures/"
const AREAS := ["calendar", "devices", "fitness", "launch", "library", "live_ride", "notices", "plan",
	"preparation", "proposals", "readings", "review", "ride", "ride_setup", "rider", "settings", "sync"]

## Every command sent, for tests.
var sent: Array[Dictionary] = []
## The next commands fail with this message.
var fail_with := ""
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
	_chat = FixtureChat.new()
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


func chat_source() -> Object:
	return _chat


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
	reply.done.emit(result)


func _apply(name_of: String, arguments: Dictionary) -> void:
	match name_of:
		"open_ride":
			set_area("review", {"open": _data.reviews.get(str(arguments.id))})
		"close_ride":
			set_area("review", {"open": null})
		"answer_publication":
			var review: Dictionary = _content.review.duplicate(true)
			if review.get("open"):
				review.open.publication = {"asked": true}
				set_area("review", review)
		"choose":
			_choose(arguments.ride)
		"choose_power_source":
			_set_field("preparation", "power_source", arguments.source)
		"choose_intensity":
			_set_field("preparation", "intensity_percent", clampi(int(arguments.percent), 50, 150))
		"zoom":
			_zoom(arguments.zoom)
		"accept", "decline":
			_answer_proposal(str(arguments.id), "accepted" if name_of == "accept" else "declined")
		"set_figure":
			_set_figure(arguments)
		"set_bike":
			_set_field("rider", "bike", arguments.bike)
		"start_ride":
			start_ride(false)
		"act":
			_act(arguments.action)
		"leave_ride":
			set_process(false)
			set_area("ride", "idle")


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
			proposals.recent.append(proposal)
	set_area("proposals", proposals)


func _set_figure(arguments: Dictionary) -> void:
	var rider: Dictionary = _content.rider.duplicate(true)
	var field: String = arguments.value.keys()[0]
	for figure in rider.figures:
		if figure.field == field:
			figure.current = {"from": arguments.from, "value": arguments.value}
	set_area("rider", rider)


## Starts the recorded ride at its first snapshot.
func start_ride(with_world: bool) -> void:
	var setup: Dictionary = _data.ride_setup.duplicate(true)
	if with_world:
		setup.world = "larch_climb"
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
			set_area("ride", {"over": {"ride": "01a29e96-a022-7c36-8dda-ffb0f1e0168c" if saved else null,
				"directory": "2026-12-23T16-00-00Z" if saved else null, "problems": [],
				"trainer": {"released_by": "level-road"}}})
			return
	set_process(live.progress == "riding")
	set_area("live_ride", {"ride": live})


## Answers every question with the conversation of the mock-up, piece by piece.
class FixtureChat extends Node:
	signal event(event: Dictionary)

	const ANSWER := "Yes. Your last hard session was **Monday**, so the sweet-spot work can wait a day without loss.\n\nI'd do it like this:\n- the sweet spot on Saturday\n- the long ride on Sunday, a little shorter since it follows a hard day"
	## Seconds between pieces; 0 answers at once.
	var delay := 0.05

	func note() -> String:
		return "Monday's 3 × 10 went as planned and your heart rate stayed steady across the efforts, so Friday goes to 3 × 12."

	func ask(_text: String) -> void:
		var events: Array = [{"type": "tool", "id": "calendar", "label": "Reading your calendar", "done": false},
			{"type": "tool", "id": "calendar", "label": "Read your calendar", "done": true}]
		var words := ANSWER.split(" ")
		for i in words.size():
			events.append({"type": "text", "text": words[i] + (" " if i < words.size() - 1 else "")})
		events.append({"type": "proposal", "id": "01a29e96-9b40-7000-8000-00000000f002"})
		events.append({"type": "end"})
		for piece in events:
			if delay > 0.0:
				await get_tree().create_timer(delay).timeout
			event.emit(piece)
