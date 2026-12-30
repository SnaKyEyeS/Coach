extends TestCase
## Every page names how wide it gets (`Screen.page_width`), and stands centred in
## that column, in the room its parent leaves it.

const WIDE := Vector2i(2560, 1440)
const USUAL := Vector2i(1280, 720)


## The pages that take the window.
const FILLING := ["getting_ready", "ride"]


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


## The coach's drawer lies over the page: the column stays where it was, in the
## middle of the window.
func test_the_drawer_moves_no_column() -> void:
	for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
		for id: String in _pages():
			var stage := await open(window)
			await _go(stage, id)
			var content := _column(stage).get_child(0) as Control
			var closed := content.get_global_rect()
			stage.shell.toggle_coach(true)
			await stage.frames(8)
			content = _column(stage).get_child(0) as Control
			equal(content.get_global_rect(), closed, "%s at %s" % [id, window])
			# A scroll bar takes a few pixels of the room.
			check(absf(content.get_global_rect().get_center().x - window.x / 2.0) <= 8.0,
				"%s at %s: in the middle of the window" % [id, window])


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


## Both bars span the window whatever the page: the mark and the first device
## stand at the bar's margin from its left edge, "Ride" and the sync's words at
## the same from its right edge.
func test_the_bars_span_the_window_on_every_page() -> void:
	for window: Vector2i in [Vector2i(1000, 900), Vector2i(1280, 900), Vector2i(1920, 1080),
			Vector2i(2560, 1440), Vector2i(3440, 1440)]:
		for zoom: int in [100, 150]:
			var stage := await open(window)
			stage.fixture.set_setting("interface.zoom", zoom)
			var seen := {}
			for id: String in ["home", "calendar", "workouts", "plans", "plan", "settings"]:
				await _go(stage, id)
				_is_spanned(stage, "%s at %s, %d %%" % [id, window, zoom], seen)


## The bars' ends are at their margins, and as they were on the pages in `seen`.
func _is_spanned(stage: Stage, what: String, seen: Dictionary) -> void:
	var bar := stage.shell.get(&"_top_bar") as TopBar
	var row := bar.ride_button.get_parent() as Control
	var mark := (row.get_child(0).get_child(0) as Control).get_global_rect()
	var ride := bar.ride_button.get_global_rect()
	var coach := bar.coach_button.get_global_rect()
	var devices := (stage.shell.status.get(&"_row") as Control).get_child(0) as Control
	var sync := stage.shell.status.get(&"_sync") as Control
	var right := stage.shell.size.x - Tokens.BAR_SIDE
	equal(mark.position.x, float(Tokens.BAR_SIDE), what + ": the mark")
	equal(devices.get_global_rect().position.x, float(Tokens.BAR_SIDE), what + ": the first device")
	equal(ride.end.x, right, what + ": Ride")
	equal(sync.get_global_rect().end.x, right, what + ": the sync")
	check(coach.end.x <= ride.position.x, what + ": Coach before Ride")
	var parts: Array = [row, row.get_child(0), bar.coach_button, bar.ride_button, sync.get_parent()]
	parts.append_array(row.find_children("*", "Button", true, false))
	var rects := parts.map(func(part: Control) -> Rect2: return part.get_global_rect())
	equal(rects, seen.get_or_add("rects", rects), what + ": the bars")


## The calendar's heading row stands in the page's column, over the grid: from its
## left edge the arrows with "Today" between them, then the month, and the buttons
## do not move with the month.
func test_the_calendar_s_heading_stands_over_its_grid() -> void:
	for window: Vector2i in [Vector2i(1000, 900), Vector2i(1280, 900), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
		for zoom: int in [100, 150]:
			var stage := await open(window)
			stage.fixture.set_setting("interface.zoom", zoom)
			await _go(stage, "calendar")
			var what := "%s, %d %%" % [window, zoom]
			var at := _heading(stage)
			var column := (_column(stage).get_child(0) as Control).get_global_rect()
			equal(at.before.position.x, column.position.x + Tokens.PAGE_SIDE, what + ": the row's left")
			equal(at.before.position.x, at.grid.position.x, what + ": the row over the grid")
			check(at.before.end.x <= at.today.position.x and at.today.end.x <= at.after.position.x,
				what + ": Today between the arrows")
			equal(at.today.position.x - at.before.end.x, at.after.position.x - at.today.end.x,
				what + ": even gaps")
			check(at.after.end.x < at.title.position.x, what + ": the month after them")
			for part: String in ["before", "today", "after"]:
				check(absf(at[part].get_center().y - at.title.get_center().y) <= 1.0,
					"%s: %s on the month's line" % [what, part])
			check(at.title.end.y <= at.grid.position.y, what + ": above the grid")
			# Through a year, the longest and the shortest names among them.
			for i in 12:
				(_button(stage, "Next month")).pressed.emit()
				await stage.frames(4)
				var now := _heading(stage)
				equal(now.title.position, at.title.position, "%s: the month in %s" % [what, now.month])
				for part: String in ["before", "after", "today"]:
					equal(now[part], at[part], "%s: %s in %s" % [what, part, now.month])


func test_a_low_window_shows_two_weeks_of_the_calendar_whole() -> void:
	var stage := await open(USUAL)
	await _go(stage, "calendar")
	var view := stage.shell.screen.get_global_rect()
	var whole := {}
	for day: Control in stage.shell.screen.find_children("*", "PanelContainer", true, false):
		if day.has_meta("date") and view.encloses(day.get_global_rect()):
			whole[day.get_global_rect().position.y] = true
	equal(whole.size(), 2, "weeks seen whole")


func _button(stage: Stage, said: String) -> Button:
	return stage.shell.screen.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return b.tooltip_text == said or b.text == said)[0]


func _heading(stage: Stage) -> Dictionary:
	var title := stage.shell.screen.find_child("Month", true, false) as Label
	var days := stage.shell.screen.find_children("*", "PanelContainer", true, false).filter(
		func(n: Node) -> bool: return n.has_meta("date"))
	var grid := (days[0] as Control).get_parent().get_parent() as Control
	return {"month": title.text, "title": title.get_global_rect(), "grid": grid.get_global_rect(),
		"before": _button(stage, "Previous month").get_global_rect(),
		"after": _button(stage, "Next month").get_global_rect(),
		"today": _button(stage, "Today").get_global_rect()}


## Zoomed in, the home page's wide layout does not keep the page wider than the
## window.
func test_the_home_page_narrows_when_zoomed_into() -> void:
	var stage := await open(Vector2i(1280, 900))
	stage.shell.go("home")
	await stage.frames(4)
	stage.fixture.set_setting("interface.zoom", 150)
	await stage.frames(10)
	check(stage.shell.screen.size.x <= stage.shell.size.x + 0.5,
		"%s in %s" % [stage.shell.screen.size.x, stage.shell.size.x])


## With a session and without, the home page stands in its column, scrolls only
## where the window is low, and draws no workout higher than it is read.
func test_the_home_page_holds_in_its_column_with_and_without_a_session() -> void:
	for layout: String in ["plan", "rest"]:
		for window: Vector2i in [Vector2i(1280, 800), Vector2i(1600, 900), Vector2i(1920, 1080), Vector2i(2560, 1440)]:
			var stage := await open(window)
			if layout == "rest":
				stage.fixture.show_home("rest")
			stage.shell.go("home")
			await stage.frames(10)
			var of := "%s at %s" % [layout, window]
			var column := _column(stage)
			var content := column.get_child(0) as Control
			_is_placed(column, of)
			var bounds := content.get_global_rect().grow(0.5)
			for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
				var rect := button.get_global_rect()
				check(not button.is_visible_in_tree() or rect.position.x >= bounds.position.x
					and rect.end.x <= bounds.end.x, "%s: %s within the column" % [of, rect])
			var page := stage.shell.screen.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
			check(not page.get_v_scroll_bar().visible, of + ": all of it in sight")
			if layout == "plan":
				for picture: Control in stage.shell.screen.find_children("*", "Control", true, false):
					if picture is ProfileView and picture.tooltip_text == "Workout profile":
						check(picture.size.y <= Tokens.PROFILE_MAX + 0.5, "%s: %s high" % [of, picture.size.y])
