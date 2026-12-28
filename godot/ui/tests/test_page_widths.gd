extends TestCase
## Every page names how wide it gets (`Screen.page_width`), and stands centred in
## that column, in the room its parent leaves it.

const WIDE := Vector2i(2560, 1440)
const USUAL := Vector2i(1280, 720)
## What a side pane at the shell's level would take.
const PANE := 380.0


## The pages that take the window.
const FILLING := ["ride"]


func _ids() -> Array:
	return Shell.SCREENS.keys() + SettingsPage.ids().filter(
		func(id: String) -> bool: return not Shell.SCREENS.has(id))


func test_every_page_names_a_width() -> void:
	for id: String in _ids():
		var script := load(Shell.SCREENS.get(id, SettingsPage.script_of(id))) as GDScript
		var page: Screen = script.new()
		var named := page.page_width()
		check(Tokens.PAGE.has(named) or named == "fill", id + " names a width: '%s'" % named)
		equal(named == "fill", id in FILLING, id + " takes the window")
		page.free()


func _go(stage: Stage, id: String) -> void:
	var plan := str(stage.fixture.object_of("plan").plans[0].id)
	match id:
		"plan":
			stage.shell.go(id, {"open": {"open_plan": {"id": plan}}})
		"plan_grid":
			stage.shell.go(id, {"open": plan})
		"recover":
			stage.fixture.interrupt()
			await stage.frames(2)
			stage.shell.go("home")
		_:
			stage.shell.go(id)
	await stage.frames(10)


## The column of the page that is up, or null.
func _column(stage: Stage) -> PageColumn:
	var found := stage.shell.screen.find_children("PageColumn", "Container", true, false)
	return found[0] if found else null


## Centred in its room, as wide as `named` allows and no wider.
func _is_placed(column: PageColumn, what: String) -> void:
	var content := column.get_child(0) as Control
	var limit := Tokens.page_column(column.width_name)
	var wanted := minf(column.size.x, maxf(limit, content.get_combined_minimum_size().x))
	check(absf(content.size.x - wanted) <= 1.0, "%s: %s wide, wanted %s" % [what, content.size.x, wanted])
	check(content.size.x <= limit + 0.5, "%s: no wider than its name: %s" % [what, content.size.x])
	check(absf(content.position.x - floorf((column.size.x - content.size.x) / 2.0)) <= 1.0, what + ": centred")


func _pages() -> Array:
	return _ids().filter(func(id: String) -> bool: return not id in FILLING)


func test_in_a_wide_window_each_page_is_a_centred_column() -> void:
	for id: String in _pages():
		var stage := await open(WIDE)
		await _go(stage, id)
		equal(stage.shell.screen_name, id, "the page")
		var column := _column(stage)
		check(column != null, id + " has a column")
		if column:
			_is_placed(column, id)
			check((column.get_child(0) as Control).size.x < 2000.0, id + ": does not stretch")


func test_in_a_usual_window_each_page_fills_it() -> void:
	for id: String in _pages():
		# The one card of an unfinished ride is narrower than any window.
		if id == "recover":
			continue
		var stage := await open(USUAL)
		await _go(stage, id)
		var column := _column(stage)
		# Workouts is a list, narrower than the window.
		if column and id != "workouts":
			equal((column.get_child(0) as Control).size.x, column.size.x, id + " fills")


func test_the_column_is_centred_in_what_a_side_pane_leaves() -> void:
	for id: String in _pages():
		var stage := await open(WIDE)
		await _go(stage, id)
		# The shell's column: the bars and the page between them.
		var all := stage.shell.screen.get_parent().get_parent() as Control
		all.offset_right = -PANE
		await stage.frames(10)
		var column := _column(stage)
		if not column:
			check(false, id + " has a column")
			continue
		_is_placed(column, id + " beside a pane")
		var content := column.get_child(0) as Control
		var middle := content.get_global_rect().get_center().x
		# A scroll bar takes a few pixels of the room.
		check(absf(middle - (WIDE.x - PANE) / 2.0) <= 8.0, "%s: in the middle of what is left: %s" % [id, middle])
		# Less room than its width: the page fills it.
		all.offset_right = -(WIDE.x - 700.0)
		await stage.frames(10)
		column = _column(stage)
		check((column.get_child(0) as Control).size.x >= column.size.x - 1.0, id + " fills what is left")


func test_the_bars_stand_in_a_column_no_narrower_than_the_page() -> void:
	var stage := await open(WIDE)
	# The home page is broader than the rest; a list keeps the bars at `wide`.
	for at: Array in [["home", "broad"], ["workouts", "wide"], ["plans", "wide"], ["home", "broad"]]:
		await _go(stage, at[0])
		var columns := stage.shell.find_children("PageColumn", "Container", true, false).filter(
			func(node: Node) -> bool:
				return not stage.shell.screen.is_ancestor_of(node) and node.is_visible_in_tree())
		check(columns.size() >= 2, "the top bar and the device bar")
		for column: PageColumn in columns:
			if (column.get_child(0) as Control).visible:
				equal(column.width_name, at[1], at[0] + ": their width")
				_is_placed(column, at[0] + ": a bar")


func test_the_page_after_a_ride_is_a_column() -> void:
	var stage := await open(WIDE)
	var said: Dictionary = Stage.Fixture.read("mockup.json").after_ride
	stage.fixture.set_area("ride_review", said.ride_review)
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": said.ride_review.ride.id,
		"problems": [], "offers": []}})
	await stage.frames(12)
	var column := _column(stage)
	check(column != null, "a column")
	if column:
		equal(column.width_name, "wide", "its width")
		_is_placed(column, "the summary")


func test_the_pictures_keep_their_shape_in_a_high_window() -> void:
	for id: String in ["home", "start"]:
		var stage := await open(WIDE)
		await _go(stage, id)
		var content := _column(stage).get_child(0) as Control
		check(content.size.y <= maxf(Tokens.PAGE_TALL, content.get_combined_minimum_size().y) + 0.5,
			"%s is no taller: %s" % [id, content.size.y])
