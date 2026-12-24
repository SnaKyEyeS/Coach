class_name WorldBuild
extends RefCounted
## One world's making, run on a thread of its own so that the host keeps
## drawing: everything goes into nodes that are in no tree. The thread touches
## only what is here; `progress`, `cancelled` and `done` are all that both sides
## use while it runs.

var progress := 0.0
var cancelled := false

var world: World
var route: Route
var land: Landscape
var settings := {}
var planting: Planting
var content: Node3D  ## terrain, plants and extras; null with `cache_only`
var rider: Rider
var cache_path := ""
var stages := {}
var error := ""
var writing := -1  ## the task writing the cache, or -1

var _id := ""
var _route_file := ""
var _quality := ""
var _opts := {}
var _cache_only := false
var _lapped := 0


func _init(world_id: String, route_file: String, quality: String, opts: Dictionary, cache_only: bool) -> void:
	_id = world_id
	_route_file = route_file
	_quality = quality
	_opts = opts
	_cache_only = cache_only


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
	while not terrain.done():
		progress = 0.05 + 0.25 * terrain.progress()
		OS.delay_msec(5)
	# Finishing also makes things worth keeping, so it is done even when
	# nothing will be shown; and the pool's tasks must be collected.
	content = Node3D.new()
	terrain.finish(content)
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
		var group := WorkerThreadPool.add_group_task(func(k: int) -> void: jobs[k].call(forks[k]), jobs.size())
		while not WorkerThreadPool.is_group_task_completed(group):
			progress = 0.3 + 0.5 * WorkerThreadPool.get_group_processed_element_count(group) / jobs.size()
			OS.delay_msec(5)
		WorkerThreadPool.wait_for_group_task_completion(group)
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
	progress = 0.86
	if not _opts.has("no-extras") and not cancelled:
		world.extras(content, planting)
		_tag("(extras)")
	_stage_done("extras")
	progress = 0.94
	rider = Rider.new(world)


## Frees what was built and not taken. Only once the thread has ended.
func discard() -> void:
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
