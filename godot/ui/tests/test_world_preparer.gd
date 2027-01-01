extends TestCase
## The worlds are made ahead as the ride will draw them. The cache keeps one file for a
## world: made ahead for another quality, it took the place of the one that a ride had
## made, and every ride at "Low" built its world again.

const WorldPreparer := preload("res://ui/screens/ride/world_preparer.gd")
const WorldView := preload("res://world/core/world_view.gd")


## Stands in for the view that builds: says what it was asked for.
class Asked extends Control:
	var last := []
	var cache_only := true

	func prepare(world: String, _route := "", quality := "medium", _from := 0.0) -> void:
		last = [world, quality]

	func release() -> void:
		pass


func _at(quality: String) -> Array:
	var stage := await open()
	var worlds: Dictionary = stage.core.object("worlds").duplicate(true)
	worlds.quality = quality
	stage.fixture.set_area("worlds", worlds)
	var preparer := WorldPreparer.new(stage.shell)
	preparer.set_process(false)
	var view := Asked.new()
	preparer._view = view
	preparer.add_child(view)
	stage.add_child(preparer)
	return [preparer, view]


func test_a_world_is_made_ahead_at_the_quality_that_is_chosen() -> void:
	for quality: String in ["low", "medium", "high"]:
		var made := await _at(quality)
		made[0]._start({"id": "flemish_sky", "name": "Flemish Sky"}, 1)
		equal(made[1].last, ["flemish_sky", quality], quality)


func test_what_is_looked_for_is_the_file_that_the_ride_reads() -> void:
	var world := World.load_world("flemish_sky")
	for quality: String in ["low", "medium", "high"]:
		var made := await _at(quality)
		equal(made[0]._file(world), WorldCache.path(world, WorldView.detail_of(quality)), quality)
	check(WorldView.detail_of("low") != WorldView.detail_of("medium"), "two qualities, two files")
	equal(WorldView.detail_of("low"), float(WorldView.LOW.density), "as the view builds it")


## One made in this session is not made again; for another quality it is.
func test_another_quality_is_made_too() -> void:
	var made := await _at("medium")
	made[0]._start({"id": "flemish_sky", "name": "Flemish Sky"}, 1)
	made[0]._made()
	check(made[0]._is_done("flemish_sky"), "made")
	var worlds: Dictionary = _stage.core.object("worlds").duplicate(true)
	worlds.quality = "low"
	_stage.fixture.set_area("worlds", worlds)
	check(not made[0]._is_done("flemish_sky"), "not made at low")


## The shares of the plants by quality, which name a world's file.
func test_the_file_of_each_quality_is_named_by_the_share_of_its_plants() -> void:
	var world := World.load_world("holloway")
	var shares := {"low": 0.5, "medium": 1.0, "high": 1.0}
	for quality: String in shares:
		var made := await _at(quality)
		equal(made[0]._file(world), WorldCache.path(world, shares[quality]), "looked for at " + quality)
	equal(float(WorldView.LOW.density), shares.low, "low")
	check(not WorldView.HIGH.has("density"), "high")


func test_a_build_for_a_quality_no_longer_chosen_is_given_up() -> void:
	var made := await _at("medium")
	var preparer: WorldPreparer = made[0]
	preparer._start({"id": "holloway", "name": "Holloway"}, 1)
	for quality: String in ["high", "low"]:
		var worlds: Dictionary = _stage.core.object("worlds").duplicate(true)
		worlds.quality = quality
		_stage.fixture.set_area("worlds", worlds)
		preparer._process(0.0)
		equal(preparer._working, "holloway" if quality == "high" else "", "at " + quality)
	check(not preparer._is_done("holloway"), "still to do")

