extends TestCase
## What is generated ahead is what a ride at the quality in force will read.

const Preparer := preload("res://ui/screens/ride/world_preparer.gd")
const Cache := preload("res://world/core/cache.gd")
const World := preload("res://world/core/world.gd")
const WorldView := preload("res://world/core/world_view.gd")
const WORLD := "holloway"
## The share of the plants each quality builds, and so what its cache is named by.
const DENSITY := {"low": 0.5, "medium": 1.0, "high": 1.0}


class StandIn extends Control:
	signal progress(value: float)
	signal world_ready(info: Dictionary)
	signal error(message: String)
	var cache_only := true
	var asked: Array = []

	func prepare(world_id: String, _route := "", quality := "medium", _from := 0.0) -> void:
		asked.append([world_id, quality])

	func release() -> void:
		pass


func _preparer(stage: Stage, quality: String) -> Preparer:
	_say(stage, quality)
	var preparer := Preparer.new(stage.shell)
	preparer._use(StandIn.new())
	return preparer


func _say(stage: Stage, quality: String) -> void:
	var worlds := stage.fixture.object_of("worlds").duplicate(true)
	worlds.quality = quality
	stage.fixture.set_area("worlds", worlds)


func test_the_quality_in_force_is_what_is_prepared() -> void:
	var stage := await open()
	var world: Variant = World.load_world(WORLD)
	for quality: String in DENSITY:
		var preparer := _preparer(stage, quality)
		equal(preparer.cache_file(world, quality), Cache.path(world, DENSITY[quality]),
			"the file looked for at " + quality)
		preparer._start({"id": WORLD, "name": "Holloway"}, 1)
		equal((preparer._view as StandIn).asked, [[WORLD, quality]], "what is built at " + quality)
		preparer.free()


func test_what_was_done_at_one_quality_is_still_to_do_at_another() -> void:
	var stage := await open()
	var preparer := _preparer(stage, "medium")
	preparer._start({"id": WORLD, "name": "Holloway"}, 1)
	(preparer._view as StandIn).world_ready.emit({})
	check(preparer._was_tried(WORLD), "not tried twice")
	_say(stage, "low")
	check(not preparer._was_tried(WORLD), "still to do at another quality")
	preparer.free()


func test_a_ride_s_density_is_the_one_named_here() -> void:
	equal(float(WorldView.LOW.density), DENSITY.low, "low")
	check(not WorldView.HIGH.has("density"), "high")
