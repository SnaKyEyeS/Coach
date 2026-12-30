extends Node
## Tells the core which graphics card the interface is on, at its start and
## again to each core it joins, and ends the app where the core says so: the
## launcher then starts it on another card (`packaging/launch.sh`). Which card
## the quality of the worlds wants is the core's to say.

## The engine's kinds of adapter, in the core's words; any other is "other".
const KINDS := {
	RenderingDevice.DEVICE_TYPE_INTEGRATED_GPU: "integrated",
	RenderingDevice.DEVICE_TYPE_DISCRETE_GPU: "dedicated",
}

var _core: CoreProxy
var _again: Callable
var _card: String
var _type: int
## The number the launcher started the engine on; "" where none starts it again.
var _number: String
var _has_told := false
## Whether the app may be ended to start again: not while it only checks itself.
var may_move := true


## `again` ends the app. The rest is what the engine says of itself, unless a
## test gives it.
func _init(core: CoreProxy, again: Callable, card := RenderingServer.get_video_adapter_name(),
		type: int = RenderingServer.get_video_adapter_type(),
		number := OS.get_environment("COACH_CARD")) -> void:
	_core = core
	_again = again
	_card = card
	_type = type
	_number = number


func _ready() -> void:
	_core.connection_changed.connect(func(status: String) -> void:
		if status == "ready":
			_tell())
	if _core.status() == "ready":
		_tell()


func _tell() -> void:
	# Without a window there is no card to tell of.
	if _card.is_empty():
		return
	var is_at_start := may_move and not _has_told
	_has_told = true
	var result: Dictionary = await _core.send({"report_graphics": {
		"number": _number.to_int() if _number.is_valid_int() else null,
		"name": _card,
		"kind": KINDS.get(_type, "other"),
		"is_at_start": is_at_start,
	}})
	var answer: Variant = result.get("answer")
	if is_at_start and answer is Dictionary and answer.get("start_again", false):
		_again.call()
