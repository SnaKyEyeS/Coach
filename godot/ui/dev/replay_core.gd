class_name ReplayCore
extends Node
## A core that says what a real one said: a scene recorded in
## `fixtures/recorded/`. It answers no command. A scene begins where the one it is
## `after` ended; then its lines are applied up to the moment asked for.

signal changed(area: String)
signal connection_changed(status: String)

const DIR := "res://ui/dev/fixtures/recorded/"

## Every command sent, as it was given.
var sent: Array = []
## The services it was asked to start again.
var restarted: Array[String] = []
var _content := {}
var _revisions := {}
## The scene's own lines that are still to come: {at_ms, line}.
var _ahead: Array = []


class Unanswered extends RefCounted:
	signal done(result: Dictionary)

var _replies: Array[Unanswered] = []


## With `at_ms` below 0 the scene is applied to its end: a still picture.
func _init(scene: String, at_ms := -1) -> void:
	_ahead = _lines(scene)
	play_to(at_ms)


func _ready() -> void:
	connection_changed.emit.call_deferred("ready")


## Applies what the host had said up to `at_ms` of the scene; below 0, all of it.
func play_to(at_ms: int) -> void:
	while not _ahead.is_empty() and (at_ms < 0 or int(_ahead[0].at_ms) <= at_ms):
		_apply(_ahead.pop_front())


## Applies what the host said next until `is_there` says so of this core. Whether that
## moment came: a recording changes when the core does, and a moment named in
## milliseconds would then hold something else.
func play_until(is_there: Callable) -> bool:
	while not is_there.call(self):
		if _ahead.is_empty():
			return false
		_apply(_ahead.pop_front())
	return true


## The lines of a scene, those of the scenes before it already applied.
func _lines(scene: String) -> Array:
	var text := FileAccess.get_file_as_string(DIR + scene + ".jsonl")
	assert(not text.is_empty(), "no recording " + scene)
	var rows := text.split("\n", false)
	var header: Dictionary = JSON.parse_string(rows[0])
	if header.get("after") != null:
		for earlier: Dictionary in _lines(str(header.after)):
			_apply(earlier)
	var lines: Array = []
	for i in range(1, rows.size()):
		var row: Dictionary = JSON.parse_string(rows[i])
		if row.has("line"):
			lines.append(row)
	return lines


func _apply(row: Dictionary) -> void:
	var message: Dictionary = row.line
	for one: Dictionary in message.get("states", []):
		for area: String in one.state:
			_content[area] = one.state[area]
			_revisions[area] = int(one.revision)
			changed.emit(area)


## For a state no recording holds.
func set_area(area: String, content: Variant) -> void:
	_content[area] = content
	_revisions[area] = revision(area) + 1
	changed.emit(area)


func state(area: String) -> Dictionary:
	if not _content.has(area):
		return {}
	var value: Variant = _content[area]
	return {area: value.duplicate(true) if value is Dictionary else value}


func revision(area: String) -> int:
	return _revisions.get(area, 0)


func areas() -> PackedStringArray:
	return PackedStringArray(_content.keys())


func send(command: Variant) -> Signal:
	sent.append(command)
	var reply := Unanswered.new()
	_replies.append(reply)
	return reply.done


## Answers every command still waiting: done.
func answer_all() -> void:
	for reply: Unanswered in _replies.duplicate():
		reply.done.emit({"ok": true, "answer": "done"})


## Answers the command sent last with where an attack was put.
func answer_placed(at_m: float) -> void:
	var reply: Unanswered = _replies.back()
	reply.done.emit({"ok": true, "answer": {"placed_attack": {"at_m": at_m}}})


## Answers the command sent last, as a host would; nothing else is answered.
func answer(ok: bool, message := "") -> void:
	var reply: Unanswered = _replies.back()
	reply.done.emit({"ok": true, "answer": "done"} if ok
		else {"ok": false, "failure": {"kind": "not_now", "message": message, "details": []}})


func restart(service: String) -> void:
	restarted.append(service)
