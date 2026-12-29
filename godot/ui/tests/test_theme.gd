extends TestCase
## The theme changes under a window that is open: what was made once, as the bars
## and the coach's drawer, takes the new colours like what is made anew.


## The palette's colours, without their alpha.
func _palette(dark: bool) -> Array:
	var all: Array = (Tokens.DARK if dark else Tokens.LIGHT).values()
	all = all + (Tokens.ZONE_FILL_DARK + Tokens.ZONE_INK_DARK if dark else Tokens.ZONE_FILL_LIGHT + Tokens.ZONE_INK_LIGHT)
	return all.map(func(hex: String) -> String: return Color(hex).to_html(false))


## Every colour a control paints of its own, by where it is set.
func _own_colours(node: Control) -> Dictionary:
	var found := {}
	if node is ColorRect:
		found["color"] = (node as ColorRect).color
	for property in node.get_property_list():
		var path: String = property.name
		var value: Variant = node.get(path)
		if path.begins_with("theme_override_colors/") and value is Color:
			found[path] = value
		elif path.begins_with("theme_override_styles/") and value is StyleBoxFlat:
			var box := value as StyleBoxFlat
			if box.draw_center:
				found[path + " fill"] = box.bg_color
			if box.border_width_left + box.border_width_top > 0:
				found[path + " edge"] = box.border_color
	return found


## Walks the whole window: every rule has the line's colour now in force, and
## nothing has a colour that only the other theme knows.
func _wrong(stage: Stage) -> Array:
	var here := _palette(Tokens.dark)
	var other := _palette(not Tokens.dark)
	var wrong := []
	for node: Control in stage.shell.find_children("*", "Control", true, false):
		if node.is_queued_for_deletion():
			continue
		var at := str(stage.shell.get_path_to(node))
		if node is ColorRect and node.custom_minimum_size in [Vector2(0, 1), Vector2(1, 0)]:
			var wanted := Tokens.c("line_strong" if node.get_parent().get_parent().get_parent() is Stepper else "line")
			if (node as ColorRect).color != wanted:
				wrong.append("rule %s is %s" % [at, (node as ColorRect).color.to_html()])
		# What is hidden is made again before it is shown.
		if not node.is_visible_in_tree():
			continue
		var own := _own_colours(node)
		for where: String in own:
			var colour := (own[where] as Color).to_html(false)
			if (own[where] as Color).a > 0.0 and colour in other and not colour in here:
				wrong.append("%s %s is %s" % [at, where, colour])
	return wrong


## As the app does it: the settings say another theme.
func _switch(stage: Stage, to: String) -> void:
	stage.shell.forced_theme = ""
	stage.fixture.set_setting("interface.theme", to)
	await stage.frames(5)
	equal(Tokens.dark, to == "dark", "the theme is " + to)


func test_what_stays_takes_the_new_theme() -> void:
	for themes: Array in [["dark", "light"], ["light", "dark"]]:
		var stage := await open(Vector2i(1440, 900), "mockup", "ready", themes[0])
		stage.shell.go("calendar")
		stage.shell.ask_coach()
		stage.core.failed.emit("Something failed.")
		await stage.frames(5)
		equal(_wrong(stage), [], "as opened in " + themes[0])
		await _switch(stage, themes[1])
		check(stage.shell.coach_panel.is_visible_in_tree(), "the drawer is open")
		equal(_wrong(stage), [], "%s to %s" % themes)


## A rule in another colour than the line's keeps its own.
func test_a_steppers_lines_stay_the_strong_ones() -> void:
	var stage := await open()
	stage.shell.go("settings")
	await stage.frames(5)
	await _switch(stage, "light")
	check(not stage.shell.find_children("*", "Stepper", true, false).is_empty(), "a stepper is shown")
	equal(_wrong(stage), [], "dark to light")


func test_the_closing_question_takes_the_new_theme() -> void:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	stage.fixture.show_snapshot(0, {"progress": "riding"})
	await stage.frames(5)
	stage.shell.request_close()
	await stage.frames(3)
	await _switch(stage, "light")
	check(stage.shell.closing_box != null, "the question is still up")
	var dim := stage.shell.closing_box.get_child(0) as ColorRect
	equal(dim.color, Tokens.c("scrim"), "its scrim")
