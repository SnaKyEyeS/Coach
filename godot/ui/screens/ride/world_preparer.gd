extends Node
## Generates the worlds' geometry ahead, one at a time, while nobody rides: a
## world's first build takes long on a cold machine, and a ride should not be
## where that happens. It fills the same cache the ride reads (see the worlds'
## `core/cache.gd`); what is there already is left alone. It gives way to a ride
## at once.

const CACHE := "res://world/core/cache.gd"
const WORLD := "res://world/core/world.gd"
## The app settles first: its first screen and its connections.
const DELAY := 2.0

var shell: Shell
var _view: Control
## The world being generated; empty while none is.
var _working := ""
var _title := ""
var _failed := {}
var _wait := DELAY
## How many of this session's have been generated, and how many there were.
var _done := 0


func _init(with_shell: Shell) -> void:
	shell = with_shell


func _ready() -> void:
	# At once, before the ride screen asks for its own world: two builds at a
	# time would share the engine's caches.
	shell.going.connect(func(to: String) -> void:
		if to in Shell.FULL and _working:
			_stop())


func _process(delta: float) -> void:
	var ride: Variant = shell.core.content("ride")
	if not (ride is String and ride == "idle") or shell.screen_name in Shell.FULL:
		if _working:
			_stop()
		_wait = DELAY
		return
	if _working:
		return
	_wait -= delta
	if _wait > 0.0:
		return
	_wait = DELAY
	var waiting := _missing()
	if waiting.is_empty():
		return
	_start(waiting[0], waiting.size())


## The worlds the core lists that this interface can draw and has not generated.
func _missing() -> Array:
	var found: Array = []
	for world in shell.core.object("worlds").get("worlds", []):
		var id := str(world.id)
		if not _failed.has(id) and not _is_cached(id):
			found.append(world)
	return found


func _is_cached(id: String) -> bool:
	var world: Variant = load(WORLD).load_world(id)
	# One that is not among this interface's cannot be generated.
	return world == null or FileAccess.file_exists(load(CACHE).path(world, 1.0))


func _start(world: Dictionary, waiting: int) -> void:
	_working = str(world.id)
	var count := "%d of %d" % [_done + 1, _done + waiting]
	_title = "Preparing %s for its first ride (%s)" % [world.name, count]
	shell.say_preparing(_title + "…")
	if not _view:
		_view = (load(WorldSlot.SCENE) as PackedScene).instantiate()
		_view.set("cache_only", true)
		_view.visible = false
		_view.connect("progress", func(value: float) -> void:
			if _working:
				shell.say_preparing("%s… %d %%" % [_title, int(value * 100.0)]))
		_view.connect("world_ready", func(_info: Dictionary) -> void:
			# Written or not, it is not tried twice.
			_failed[_working] = true
			_done += 1
			_end())
		_view.connect("error", func(_message: String) -> void:
			_failed[_working] = true
			_end())
		add_child(_view)
	_view.prepare(_working)


func _stop() -> void:
	_view.release()
	_end()


func _end() -> void:
	_working = ""
	shell.say_preparing("")
