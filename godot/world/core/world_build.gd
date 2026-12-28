class_name WorldBuild
extends RefCounted
## One world's making, run as a task of the engine's pool so that the host keeps
## drawing: everything goes into nodes that are in no tree. The thread touches
## only what is here; `progress` and `cancelled` are all that both sides use
## while it runs. A pool task, not a Thread: an engine that quits mid-build
## lets its pool's running tasks end before it takes the scripts away.
##
## The main thread never waits for it: the task may be waiting for the main
## loop (reading a mesh back, loading a resource), and a wait would then never
## end. A build given up is told so, kept here, and collected on a later frame.
## It stops at the next step, and leaves its own pool work to be collected then.
##
## Only when the engine itself quits is there a wait (Guard), for the engine
## hangs or crashes if it ends with a task running. That wait can serve the
## renderer but not the main loop's queue, which `load()` from a task needs for
## anything not yet loaded: so every script and shader a world may load is
## loaded beforehand (sources()).

const QUIT_PATIENCE_MS := 30000  ## then the engine's own end is left to happen
const High := preload("high.gd")

## Builds given up whose threads have not ended.
static var _retired: Array[WorldBuild] = []
static var _all: Array[WorldBuild] = []  ## started and not yet discarded
static var _guard: Node

var task := -1  ## run()'s, until collected
var progress := 0.0
var cancelled := false

var world: World
var route: Route
var land: Landscape
var settings := {}
var sky: Material  ## made before the terrain is finished and before extras()
var planting: Planting
var content: Node3D  ## terrain, plants and extras; null with `cache_only`
var rider: Rider
var cache_path := ""
var stages := {}
var error := ""
var writing := -1  ## the task writing the cache, or -1
var held: Array[Resource] = []  ## what was loaded beforehand, so that it stays

var _id := ""
var _route_file := ""
var _quality := ""
var _opts := {}
var _cache_only := false
var _lapped := 0
var _terrain: Terrain  ## set while its group of tasks is not collected
var _scatter := -1  ## likewise, the plant jobs'


func _init(world_id: String, route_file: String, quality: String, opts: Dictionary, cache_only: bool) -> void:
	_id = world_id
	_route_file = route_file
	_quality = quality
	_opts = opts
	_cache_only = cache_only


## Every script and shader the building of `world_id` may load.
static func sources(world_id: String) -> PackedStringArray:
	var out := PackedStringArray()
	for dir: String in ["core", "kits", "worlds/" + world_id]:
		var path := World.root().path_join(dir)
		if DirAccess.dir_exists_absolute(path) or not DirAccess.get_files_at(path).is_empty():
			_list(path, out)
	return out


static func _list(dir: String, out: PackedStringArray) -> void:
	for f in DirAccess.get_files_at(dir):
		var name := f.trim_suffix(".remap")
		if name.ends_with(".gd") or name.ends_with(".gdshader"):
			out.append(dir.path_join(name))
	for d in DirAccess.get_directories_at(dir):
		_list(dir.path_join(d), out)


func start() -> void:
	if not _guard:
		_guard = Guard.new()
		(Engine.get_main_loop() as SceneTree).root.add_child.call_deferred(_guard)
	_all.append(self)
	task = WorkerThreadPool.add_task(run, true)


func running() -> bool:
	return task >= 0 and not WorkerThreadPool.is_task_completed(task)


## Whether anything of this build is still at work.
func busy() -> bool:
	return running() or (_terrain != null and not _terrain.done()) \
		or (_scatter >= 0 and not WorkerThreadPool.is_group_task_completed(_scatter)) \
		or (writing >= 0 and not WorkerThreadPool.is_task_completed(writing))


## Collects run()'s task. Only when not running().
func join() -> void:
	if task >= 0:
		WorkerThreadPool.wait_for_task_completion(task)
		task = -1


## Done with this build, at whatever stage: returns at once.
func retire() -> void:
	cancelled = true
	if not busy():
		discard()
		return
	var tree := Engine.get_main_loop() as SceneTree
	if _retired.is_empty():
		tree.process_frame.connect(WorldBuild._reap)
	_retired.append(self)


static func any_retired() -> bool:
	return not _retired.is_empty()


## Under the tree's root, so that it leaves the tree only when the engine ends.
class Guard extends Node:
	func _exit_tree() -> void:
		WorldBuild._end_all()


static func _end_all() -> void:
	for b in _all:
		b.cancelled = true
	var until := Time.get_ticks_msec() + QUIT_PATIENCE_MS
	while _all.any(func(b: WorldBuild) -> bool: return b.busy()) and Time.get_ticks_msec() < until:
		RenderingServer.force_sync()
		OS.delay_msec(2)
	for b: WorldBuild in _all.duplicate():
		if not b.busy():
			b.discard()
	_retired.clear()


static func _reap() -> void:
	for i in range(_retired.size() - 1, -1, -1):
		if not _retired[i].busy():
			_retired[i].discard()
			_retired.remove_at(i)
	if _retired.is_empty():
		(Engine.get_main_loop() as SceneTree).process_frame.disconnect(WorldBuild._reap)


func run() -> void:
	_lapped = Time.get_ticks_msec()
	world = World.load_world(_id)
	if not world:
		error = "cannot load world " + _id
		return
	world.route_override = _route_file
	var data: Variant = JSON.parse_string(FileAccess.get_file_as_string(world.route_path()))
	if not data is Dictionary or data.get("points", []).size() < 2:
		error = "cannot read route " + world.route_path()
		return
	route = Route.load_file(world.route_path())
	var detail := float(_opts.get("density", "1"))
	if _opts.has("no-fades") or _opts.has("no-batch"):
		_opts["no-cache"] = "1"  # its cells are cut differently
	cache_path = WorldCache.path(world, detail)
	var cache := {} if _opts.has("no-cache") else WorldCache.read(cache_path)
	Landscape.pending = cache.get("land", {})
	_stage_done("read")
	land = world.make_land(route)
	_stage_done("land")
	Landscape.pending = {}
	settings = world.settings(_opts.get("time", ""))
	if cancelled:
		return
	var terrain := world.make_terrain(land)
	terrain.batch = not _opts.has("no-batch")
	terrain.begin(cache.get("terrain", []))
	_terrain = terrain
	while not terrain.done():
		if cancelled:
			return
		progress = 0.05 + 0.25 * terrain.progress()
		OS.delay_msec(5)
	# Finishing also makes things worth keeping, so it is done even when
	# nothing will be shown; and the pool's tasks must be collected.
	# The order worlds rely on: sky_material() before terrain.finish(), plants
	# and extras(), which may bake into it.
	sky = world.sky_material()
	content = Node3D.new()
	terrain.finish(content)
	_terrain = null
	_tag("(terrain)")
	_stage_done("terrain")
	planting = Planting.new(land, world)
	planting.detail = detail
	planting.batch = not _opts.has("no-batch")
	planting.fades = not _opts.has("no-fades")
	planting.reach = float(_opts.get("range", "1"))
	planting.rules = world.quality_rules(_quality)
	var cells: Array = cache.get("cells", [])
	if cells.is_empty() and not cancelled:
		var jobs := world.plant_jobs()
		var forks: Array[Planting] = []
		for k in jobs.size():
			forks.append(planting.fork(k))
		_scatter = WorkerThreadPool.add_group_task(func(k: int) -> void:
			if not cancelled:
				jobs[k].call(forks[k]), jobs.size())
		while not WorkerThreadPool.is_group_task_completed(_scatter):
			if cancelled:
				return
			progress = 0.3 + 0.5 * WorkerThreadPool.get_group_processed_element_count(_scatter) / jobs.size()
			OS.delay_msec(5)
		WorkerThreadPool.wait_for_group_task_completion(_scatter)
		_scatter = -1
		for f in forks:
			planting.merge(f)
		cells = planting.bake()
		if not _opts.has("no-cache"):
			var kept := {"land": land.snapshot(), "terrain": terrain.arrays(), "cells": cells}
			writing = WorkerThreadPool.add_task(WorldCache.write.bind(cache_path, world.id, kept))
	_stage_done("scatter")
	progress = 0.82
	if _cache_only or cancelled:
		content.free()
		content = null
		return
	planting.spawn(content, cells)
	_stage_done("spawn")
	if cancelled:
		return
	progress = 0.86
	if not _opts.has("no-extras") and not cancelled:
		world.extras(content, planting)
		_tag("(extras)")
	_stage_done("extras")
	if _opts.has("sun-shadows") and not cancelled:
		High.sunlit(content, settings.get("high", {}), 0.65 if _opts.has("contact") else 1.0)
		_stage_done("sunlit")
	if cancelled:
		return
	progress = 0.94
	rider = Rider.new(world)


## Collects the pool's work and frees what was built and not taken. Only when
## not busy().
func discard() -> void:
	_all.erase(self)
	join()
	if _terrain:
		var spare := Node3D.new()
		_terrain.finish(spare)
		spare.free()
		_terrain = null
	if _scatter >= 0:
		WorkerThreadPool.wait_for_group_task_completion(_scatter)
		_scatter = -1
	if writing >= 0:
		WorkerThreadPool.wait_for_task_completion(writing)
		writing = -1
	for n: Node in [content, rider]:
		if n and not n.is_inside_tree():
			n.free()
	content = null
	rider = null


## Names what is not yet named, for --stats.
func _tag(owner_name: String) -> void:
	for n: Node in content.find_children("*", "GeometryInstance3D", true, false):
		if not n.has_meta("kind"):
			n.set_meta("kind", owner_name)


func _stage_done(name: String) -> void:
	var now := Time.get_ticks_msec()
	stages[name] = now - _lapped
	_lapped = now
