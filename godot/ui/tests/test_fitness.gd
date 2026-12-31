extends TestCase
## The fitness: its card on the home page, its line and the weeks' loads on the
## calendar, and the full chart. The figures are the core's, made of an invented
## history (`fixtures/golden/fitness.json`).


## The home page or the calendar with the fitness of `made`.
func _page(page: String, made := "plan", window := Vector2i(1440, 900), layout := "plan") -> Stage:
	var stage := await open(window)
	stage.fixture.show_fitness(made)
	if page == "calendar":
		stage.shell.go("calendar")
	else:
		stage.fixture.show_home(layout)
	await stage.frames(6)
	return stage


func _button(stage: Stage, key: String) -> BaseButton:
	for node in stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == key and (node as Control).is_visible_in_tree():
			return node
	return null


func _press(stage: Stage, key: String) -> void:
	var button := _button(stage, key)
	check(button != null, "there is " + key)
	if button:
		button.pressed.emit()
	await stage.frames(5)


func _plot(stage: Stage) -> Control:
	return stage.shell.popover.find_child("FitnessPlot", true, false) as Control


func test_the_card_takes_the_same_place_in_both_of_home_s_shapes() -> void:
	for layout in ["plan", "two", "done", "rest", "none"]:
		for window: Vector2i in [Vector2i(1280, 720), Vector2i(1920, 1080)]:
			var stage := await _page("home", "plan", window, layout)
			var card := stage.shell.screen.find_child("Fitness card", true, false) as Control
			check(card != null, "there is the card, " + layout)
			if card:
				var rect := card.get_global_rect()
				check(rect.end.x <= window.x and rect.position.x >= 0, "%s %s: across %s" % [layout, window, rect])
				check(rect.size.y > 80.0, "%s %s: high enough %s" % [layout, window, rect])
			check(stage.shell.screen.find_child("Last ride", true, false) == null, "no last ride, " + layout)
			close()


func test_the_card_shows_three_figures_and_the_curve_and_opens_the_chart() -> void:
	var stage := await _page("home")
	var card: Dictionary = stage.core.object("fitness").card
	var shown := stage.find_text(str(card.figures[0].value_text), stage.shell.screen)
	check(shown != null, "the figure")
	for figure: Dictionary in card.figures:
		for text: String in [figure.label, figure.note_text]:
			check(stage.texts().contains(text), text)
	check(stage.shell.screen.find_child("FitnessCurve", true, false) != null, "the curve")
	await _press(stage, "fitness")
	check(stage.shell.popover is FitnessDialog, "the full chart")


func test_a_card_with_nothing_to_show_says_why_in_a_line() -> void:
	for made in ["no_rides", "no_ftp"]:
		var stage := await _page("home", made)
		var card: Dictionary = stage.core.object("fitness").card
		check(stage.texts().contains(str(card.empty_text)), str(card.empty_text))
		check(stage.shell.screen.find_child("FitnessCurve", true, false) == null, "no curve, " + made)
		check(_button(stage, "fitness") == null, "nothing to open, " + made)
		close()


func test_the_calendar_s_line_stands_left_and_moves_nothing() -> void:
	var places := []
	for made in ["no_rides", "plan"]:
		var stage := await _page("calendar", made)
		var bring := stage.shell.screen.find_child("Import", true, false) as Control
		check(bring != null, "Import stands")
		places.append(bring.get_global_rect() if bring else Rect2())
		var line := stage.shell.screen.find_child("Fitness line", true, false) as Control
		if made == "plan":
			var said: Dictionary = stage.core.object("fitness").line
			check(stage.texts().contains(str(said.text)) and stage.texts().contains(str(said.zone_name)),
				"the line's words")
			check(line.get_global_rect().end.x < stage.shell.size.x / 2.0, "at the left")
			await _press(stage, "calendar fitness")
			check(stage.shell.popover is FitnessDialog, "the full chart")
		else:
			check(line == null, "no line without figures")
		close()
	equal(places[0], places[1], "Import does not move")


func test_each_week_ends_with_its_load() -> void:
	var stage := await _page("calendar")
	var weeks: Array = stage.core.object("calendar").weeks
	var bars := stage.shell.screen.find_children("LoadBar*", "", true, false)
	equal(bars.size(), weeks.size(), "room for a bar in every week")
	var high := {}
	for bar: Control in bars:
		high[bar.size.y] = true
	equal(high.size(), 1, "all as high, with a load or without")
	for week: Dictionary in weeks:
		if week.totals.load_text != null:
			check(stage.texts().contains(str(week.totals.load_text)), str(week.totals.load_text))


func test_the_plan_page_has_no_week_loads() -> void:
	var stage := await open()
	stage.shell.go("plans")
	await stage.frames(4)
	check(stage.shell.screen.find_children("LoadBar*", "", true, false).is_empty(), "no bar")


func test_the_chart_opens_at_three_months_and_changes_its_period() -> void:
	var stage := await _page("home")
	await _press(stage, "fitness")
	var chart: Dictionary = stage.core.object("fitness").chart
	var texts := stage.texts()
	for wanted: String in [chart.title_text, chart.heading_text,
			chart.about_text, chart.forecast.ahead_legend_text, chart.forecast.note_text]:
		check(texts.contains(wanted), wanted)
	for i in chart.periods.size():
		await _press(stage, "period %d" % i)
		var plot := _plot(stage)
		var shown: Variant = plot.get("_period")
		equal(float(shown.first), float(chart.periods[i].first), "period %d" % i)
		check(shown.last - chart.today < [42, 91, 365][i], "no more ahead than the period is long, %d" % i)
		equal(shown.goals.size(), chart.periods[i].goals.size(), "the goals the core sends, %d" % i)
		var panel := stage.shell.popover.panel_rect()
		check(panel.position.y >= 0.0 and panel.end.y <= stage.shell.size.y,
			"period %d: inside the window %s" % [i, panel])


func test_without_a_followed_plan_nothing_is_told_ahead() -> void:
	var stage := await _page("home", "no_plan")
	await _press(stage, "fitness")
	equal(stage.core.object("fitness").chart.forecast, null, "no forecast")
	var popup := stage.shell.popover
	check(popup.find_child("Ahead", true, false) == null, "no note about it")
	var told: Dictionary = stage.fixture.read("golden/fitness.json").plan.chart.forecast
	check(not stage.texts().contains(str(told.ahead_legend_text)), "no label")


func test_the_chart_says_when_its_early_figures_are_low() -> void:
	var stage := await _page("home", "recent")
	await _press(stage, "fitness")
	var chart: Dictionary = stage.core.object("fitness").chart
	var said: String = chart.periods[chart.usual_period].note_text
	check(stage.texts().contains(said), said)


func test_the_chart_fits_a_low_window() -> void:
	var stage := await _page("home", "plan", Vector2i(1280, 720))
	await _press(stage, "fitness")
	var panel := stage.shell.popover.panel_rect()
	check(panel.position.y >= 0.0 and panel.end.y <= 720.0, "inside the window %s" % panel)
	check(_plot(stage).size.y >= 250.0, "the plot keeps its height")


func test_the_chart_closes_by_escape_the_cross_and_outside() -> void:
	var stage := await _page("home")
	for way in ["escape", "cross", "outside"]:
		await _press(stage, "fitness")
		check(stage.shell.popover is FitnessDialog, "open, " + way)
		match way:
			"escape":
				stage.key(KEY_ESCAPE)
			"cross":
				await _press(stage, "fitness close")
			"outside":
				stage.click(Vector2(20, 450))
		await stage.frames(6)
		check(stage.shell.popover == null, "closed by " + way)


func test_the_chart_follows_the_core_and_closes_when_there_is_none() -> void:
	var stage := await _page("home")
	await _press(stage, "fitness")
	await _press(stage, "period 0")
	stage.fixture.show_fitness("no_plan")
	await stage.frames(6)
	check(stage.shell.popover.find_child("Ahead", true, false) == null, "made again")
	equal(float(_plot(stage).get("_period").first), float(stage.core.object("fitness").chart.periods[0].first),
		"with the period kept")
	stage.fixture.show_fitness("no_rides")
	await stage.frames(6)
	check(stage.shell.popover == null, "closed")
