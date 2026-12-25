extends TestCase
## A free step claims no target: every drawing of a workout outlines it instead
## of filling it.

const Graph := preload("res://ui/screens/ride/b2/graph.gd")


func test_a_free_block_is_outlined_and_the_others_are_filled() -> void:
	var free := Draw.block_look({"zone": null, "is_free": true})
	equal(free.fill.a, 0.0, "no fill")
	check(free.edge.a > 0.0, "an outline")
	for block: Dictionary in [{"zone": 4, "is_free": false}, {"zone": null}]:
		var held := Draw.block_look(block)
		check(held.fill.a > 0.0 and held.edge.a == 0.0, "filled: %s" % block)


func test_the_ride_view_s_graph_knows_which_part_is_free() -> void:
	var graph := Graph.new()
	var held := Graph.Block.new(0.0, 0.5, 0.4, 0.4, 2)
	var free := Graph.Block.new(0.5, 1.0, 0.6, 0.6, 0)
	free.free = true
	var blocks: Array[Graph.Block] = [held, free]
	graph.blocks = blocks
	graph.now = 0.75
	equal(graph.parts().map(func(part: Dictionary) -> bool: return part.free), [false, true, true],
		"the free step, ridden and to come")
	graph.free()


func test_without_a_height_it_is_a_band_that_reads_as_no_target() -> void:
	var band := Draw.block_look({"zone": null, "is_free": true, "has_height": false})
	check(band.is_band and band.fill.a > 0.0 and band.fill.a < 0.3, "pale, over the whole height")
	check(not Draw.block_look({"zone": null, "is_free": true, "has_height": true}).is_band, "a height is drawn")
	var graph := Graph.new()
	var open_end := Graph.Block.new(0.0, 1.0, 0.33, 0.33, 0)
	open_end.free = true
	open_end.has_height = false
	var blocks: Array[Graph.Block] = [open_end]
	graph.blocks = blocks
	equal(graph.parts().map(func(part: Dictionary) -> bool: return part.has_height), [false], "the graph knows")
	graph.free()


func test_the_ride_view_takes_it_from_the_step() -> void:
	var stage := await open()
	stage.fixture.start_ride(true)
	stage.fixture.hold()
	await stage.frames(5)
	var setup: Dictionary = stage.fixture.object_of("ride_setup").duplicate(true)
	setup.ride.workout.steps[0].merge({"is_free": true, "has_height": false}, true)
	stage.fixture.set_area("ride_setup", setup)
	await stage.frames(6)
	var graph: Graph = stage.shell.screen.get("layout").graph
	check(graph.blocks[0].free and not graph.blocks[0].has_height, "as the step says")
	check(not graph.blocks[1].free and graph.blocks[1].has_height, "and only that one")
