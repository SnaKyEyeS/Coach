extends Node
## Generates the worlds' geometry ahead, one at a time, while nobody rides: a
## world's first build takes long on a cold machine, and a ride should not be
## where that happens. It fills the same cache the ride reads (see the worlds'
## `core/cache.gd`), so it makes them as the ride will draw them: the cache holds one
## file for a world, and another quality has other plants. What is there already is
## left alone. It gives way to a ride at once.

const CACHE := "res://world/core/cache.gd"
const WORLD := "res://world/core/world.gd"
const VIEW := "res://world/core/world_view.gd"
## The app settles first: its first screen and its connections.
const DELAY := 2.0

var shell: Shell
var _view: Control
## The world being generated; empty while none is.
var _working := ""
var _title := ""
## What is not tried again: a world and what its quality asks of the cache.
var _tried := {}
var _trying := []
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
		# The cache it would write is not the one a ride would read any more.
		if _trying[1] != _detail():
			_stop()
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
		if not _is_done(id) and not _is_cached(id):
			found.append(world)
	return found


## As the ride has it.
func _quality() -> String:
	var forced := WorldSlot.forced_quality
	return forced if forced else Format.text(shell.core.object("worlds"), "quality", "medium")


func _detail() -> float:
	return load(VIEW).detail_of(_quality())


func _is_done(id: String) -> bool:
	return _tried.has([id, _detail()])


func _is_cached(id: String) -> bool:
	var world: Variant = load(WORLD).load_world(id)
	# One that is not among this interface's cannot be generated.
	return world == null or FileAccess.file_exists(_file(world))


## The file that a ride in this world reads.
func _file(world: Variant) -> String:
	return load(CACHE).path(world, _detail())


func _start(world: Dictionary, waiting: int) -> void:
	_working = str(world.id)
	_trying = [_working, _detail()]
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
			_done += 1
			_made())
		_view.connect("error", func(_message: String) -> void:
			_made())
		add_child(_view)
	_view.prepare(_working, "", _quality())


## Written or not, it is not tried twice.
func _made() -> void:
	_tried[_trying] = true
	_end()


func _stop() -> void:
	_view.release()
	_end()


func _end() -> void:
	_working = ""
	shell.say_preparing("")
