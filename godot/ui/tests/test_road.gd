extends TestCase
## Where to ride: the two lists, from plain values, and before a ride.

const WORLDS := [
	{"id": "", "name": "No world", "routes": [
		{"id": "flat", "name": "Flat road", "length_m": null, "climb_m": null},
		{"id": "g1", "name": "Demo loop", "length_m": 29203.0, "climb_m": 272.0}]},
	{"id": "w1", "name": "One", "routes": [{"id": "", "name": "The Round", "length_m": 9400.0, "climb_m": 231.0}]},
	{"id": "w2", "name": "Two", "routes": [
		{"id": "a", "name": "Short", "length_m": 4000.0, "climb_m": 10.0},
		{"id": "b", "name": "Long", "length_m": 40000.0, "climb_m": 900.0}]}]


func _lists(picker: RoadPicker) -> Dictionary:
	var lists := {}
	for list: OptionButton in picker.find_children("*", "OptionButton", true, false):
		var names: Array = []
		for i in list.item_count:
			names.append(list.get_item_text(i))
		lists[list.tooltip_text] = [names, list.get_item_text(list.selected), list]
	return lists


func _said(picker: RoadPicker) -> String:
	return " ".join(picker.find_children("*", "Label", true, false).map(
		func(l: Label) -> String: return l.text))


func _show(world: String, route: String) -> RoadPicker:
	var picker := RoadPicker.new(WORLDS, world, route)
	add_child(picker)
	picker.queue_free.call_deferred()
	return picker


func test_no_world_offers_the_flat_road_and_the_routes() -> void:
	var lists := _lists(_show("", "flat"))
	equal(lists.World[0], ["No world", "One", "Two"], "the worlds, none first")
	equal(lists.Route[0], ["Flat road", "Demo loop"], "the roads")
	equal(lists.Route[1], "Flat road", "preselected")
	check(_said(_show("", "g1")).contains("29 km · 272 m of climbing"), "a chosen route's figures")


func test_a_world_of_one_route_says_it_in_a_line() -> void:
	var picker := _show("w1", "")
	check(not _lists(picker).has("Route"), "no list for one route")
	check(_said(picker).contains("The Round · 9 km · 231 m of climbing"), "its line")


func test_a_world_of_two_routes_needs_nothing_new() -> void:
	var picker := _show("w2", "b")
	equal(_lists(picker).Route[1], "Long", "the chosen one")
	var told: Array = []
	picker.chosen.connect(func(world: String, route: String) -> void: told.append([world, route]))
	(_lists(picker).Route[2] as OptionButton).item_selected.emit(0)
	(_lists(picker).World[2] as OptionButton).item_selected.emit(0)
	equal(told, [["w2", "a"], ["", "flat"]], "what is told")


func test_before_a_ride_the_choice_is_sent() -> void:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("start")
	await stage.frames(4)
	var picker: RoadPicker = stage.shell.screen.find_children("*", "VBoxContainer", true, false).filter(
		func(n: Node) -> bool: return n is RoadPicker)[0]
	var world := _lists(picker).World[2] as OptionButton
	stage.fixture.sent.clear()
	world.item_selected.emit(1)
	await stage.frames(4)
	var id := str(stage.fixture.object_of("worlds").worlds[0].id)
	equal(stage.fixture.sent, [{"choose_place": {"place": {"world": id}}}], "a world")


func test_an_open_list_is_not_taken_away() -> void:
	var stage := await open(Vector2i(1440, 900))
	stage.shell.go("start")
	await stage.frames(4)
	var list: OptionButton = stage.shell.screen.find_children("*", "OptionButton", true, false)[0]
	list.show_popup()
	await stage.frames(2)
	stage.fixture.set_area("preparation", stage.fixture.object_of("preparation"))
	await stage.frames(4)
	check(is_instance_valid(list) and list.is_inside_tree(), "it stays")
	list.get_popup().hide()
	await stage.frames(5)
	check(not is_instance_valid(list) or not list.is_inside_tree(), "and the page follows when it closes")
