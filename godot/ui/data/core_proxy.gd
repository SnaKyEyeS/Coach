class_name CoreProxy
extends Node
## The autoload `Core`: the one way the interface reads and changes anything.
##
## It has the face of the core client (`state`, `revision`, `send`, `areas`,
## `changed`, `connection_changed`) and passes on to one backend: the client of
## the core's host process (`res://core/core_client.gd`) or the fixtures
## (`res://ui/dev/fixture_core.gd`). The switch is `-- --core=client|fixture`,
## else the project setting `coach/core`.

signal changed(area: String)
signal connection_changed(status: String)
## A service beside the core (the coach's chat) tells something.
signal event(service: String, event: Variant)
## Events were missed: ask the service how things stand.
signal events_missed()
## A command is being sent.
signal sent()
## `build_trouble` says something else.
signal trouble_changed()

## What is said of a refused command that comes with no reason.
const REFUSED := "That did not work."
const CLIENT := "res://core/core_client.gd"
const FIXTURE := "res://ui/dev/fixture_core.gd"

var backend: Node
var _status := "connecting"
var _left := false


## `given` replaces the chosen backend: tests bring their own.
func _init(given: Node = null) -> void:
	backend = given if given else _chosen()
	backend.connect("changed", func(area: String) -> void: changed.emit(area))
	backend.connect("connection_changed", _on_connection)
	if backend.has_signal("event"):
		backend.connect("event", func(service: String, told: Variant) -> void: event.emit(service, told))
		backend.connect("events_missed", func() -> void: events_missed.emit())
	if backend.has_signal("trouble_changed"):
		backend.connect("trouble_changed", func() -> void: trouble_changed.emit())
	add_child(backend)


static func _chosen() -> Node:
	var wanted := str(ProjectSettings.get_setting("coach/core", "auto"))
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--core="):
			wanted = argument.trim_prefix("--core=")
	if wanted == "auto":
		wanted = "client" if ResourceLoader.exists(CLIENT) else "fixture"
	return load(CLIENT if wanted == "client" else FIXTURE).new()


## For an app that is closing: the backend is taken off the tree, at which the
## client closes its connection (the host sees it leave) and no longer looks for
## one. What was asked has been sent; no answer comes any more.
func leave() -> void:
	if not _left:
		_left = true
		remove_child(backend)


func _notification(what: int) -> void:
	if what == NOTIFICATION_PREDELETE and _left:
		backend.free()


## Whether the core is the real one, not the fixtures.
func is_real() -> bool:
	return backend.get_script().resource_path == CLIENT


## The last status announced: what a screen made later starts from.
func status() -> String:
	return _status


func state(area: String) -> Dictionary:
	return backend.state(area)


func revision(area: String) -> int:
	return backend.revision(area)


func areas() -> PackedStringArray:
	return backend.areas()


## `command` is `{name: arguments}`, or the name alone, as an offer of the core
## may give it.
func send(command: Variant) -> Signal:
	sent.emit()
	return backend.send(command)


## "", "older_ride" or "old_window": see the client.
func build_trouble() -> String:
	return backend.build_trouble() if backend.has_method("build_trouble") else ""


## Starts a core again after it was given up.
func try_again() -> void:
	if backend.has_method("try_again"):
		backend.try_again()


## The services beside the core; empty before the first connection.
func services() -> PackedStringArray:
	return backend.services() if backend.has_method("services") else PackedStringArray()


## Says something to a service; what comes of it is told by `event`.
func tell(service: String, message: Variant) -> void:
	if backend.has_method("tell"):
		backend.tell(service, message)


## Has a failed service started again; `system` says when it runs.
func restart(service: String) -> void:
	if backend.has_method("restart"):
		backend.restart(service)


## The content of an area: `{}` or null while there is none. The wire writes a
## state as `{"<area>": content}`; a backend may give either form.
func content(area: String) -> Variant:
	var all: Dictionary = backend.state(area)
	if all.size() == 1 and all.has(area):
		return all[area]
	return all


## `content` of an area whose content is an object.
func object(area: String) -> Dictionary:
	var value: Variant = content(area)
	return value if value is Dictionary else {}


## Sends a command and says whether it went well; a failure is announced.
func act(name: String, arguments: Variant = null) -> Dictionary:
	var result: Dictionary = await send({name: arguments})
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		failed.emit(str(failure.get("message", REFUSED)))
	return result


signal failed(message: String)


func _on_connection(status_now: String) -> void:
	_status = status_now
	connection_changed.emit(status_now)
