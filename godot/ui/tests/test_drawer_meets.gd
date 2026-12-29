extends TestCase
## The coach's drawer beside what else the app has: whatever is dragged, the
## columns of a wide window, the bar's messages and the workout editor.


func _move(stage: Stage, at: Vector2, held: bool, pressed: Variant = null) -> void:
	var motion := InputEventMouseMotion.new()
	motion.relative = at - stage.get_mouse_position()
	motion.position = at
	motion.global_position = at
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT if held else 0
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	stage.push_input(motion, true)
	if pressed != null:
		var button := InputEventMouseButton.new()
		button.button_index = MOUSE_BUTTON_LEFT
		button.position = at
		button.global_position = at
		button.pressed = pressed
		stage.push_input(button, true)


func _open_with_drawer(page: String, window := Vector2i(1280, 720)) -> Stage:
	var stage := await open(window)
	stage.shell.set_slide(0.0)
	match page:
		"plan", "plan_grid":
			# A plan that is not followed: all of it can be moved.
			var plan: Dictionary = stage.fixture.object_of("plan").plans.filter(
				func(one: Dictionary) -> bool: return one.name == "Base, 8 weeks")[0]
			stage.shell.go(page, {"open": {"open_plan": {"id": plan.id}} if page == "plan" else plan.id})
		"home":
			stage.fixture.show_home("plan")
			stage.shell.go(page)
		_:
			stage.shell.go(page)
	await stage.frames(8)
	stage.shell.toggle_coach(true)
	await stage.frames(5)
	return stage


## The first thing of the page that can be picked up: in sight, and the drag
## begins when it is pulled.
func _pick_up(stage: Stage) -> bool:
	for node: Control in stage.shell.screen.find_children("*", "Control", true, false):
		var draggable := node is SessionCard or node.name.begins_with("Session ") \
			or node.name.begins_with("Day ") and stage.shell.screen_name == "home" or node.name.begins_with("Workout ")
		var rect := node.get_global_rect()
		if not draggable or not node.is_visible_in_tree() or rect.get_center().y > stage.size.y - 60 \
				or rect.get_center().x > stage.size.x - Tokens.COACH_WIDTH:
			continue
		var start := rect.get_center()
		_move(stage, start, true, true)
		_move(stage, start + Vector2(40, 40), true)
		await stage.frames(3)
		if stage.gui_is_dragging():
			return true
		_move(stage, start + Vector2(40, 40), false, false)
		stage.shell.close_popover()
		await stage.frames(3)
		if not stage.shell.coach_open:
			return false
	return false


## It steps aside for every drag and comes back, and nothing else moves for
## that: not the page, not the bar with what it says.
func test_the_drawer_steps_aside_for_whatever_is_dragged() -> void:
	for page: String in ["calendar", "plan", "plan_grid", "home"]:
		var stage := await _open_with_drawer(page)
		stage.core.failed.emit("The ride could not be sent.")
		await stage.frames(5)
		var whole := stage.shell.screen.get_global_rect()
		var bar := stage.shell.status.get_global_rect()
		var line := stage.shell.status.message.get_global_rect()
		var panel := stage.shell.coach_panel
		check(panel.is_visible_in_tree(), page + ": open")
		if not await _pick_up(stage):
			check(false, page + ": nothing could be picked up")
			continue
		check(not panel.visible, page + ": aside while carried")
		check(stage.shell.coach_open, page + ": still open")
		equal(stage.shell.screen.get_global_rect(), whole, page + ": the page during")
		equal(stage.shell.status.get_global_rect(), bar, page + ": the bar during")
		# Let go where nothing takes it.
		_move(stage, Vector2(2, stage.size.y - 2), true)
		_move(stage, Vector2(2, stage.size.y - 2), false, false)
		await stage.frames(5)
		check(panel.visible, page + ": back after the drop")
		equal(stage.shell.screen.get_global_rect(), whole, page + ": the page after")
		equal(stage.shell.status.get_global_rect(), bar, page + ": the bar after")
		equal(stage.shell.status.message.get_global_rect(), line, page + ": the message")


func _covered(stage: Stage) -> Array:
	var pane := stage.shell.coach_panel.get_global_rect()
	return stage.shell.screen.find_children("*", "Control", true, false).filter(func(one: Control) -> bool:
		if one.focus_mode != Control.FOCUS_ALL or not one.is_visible_in_tree():
			return false
		var rect := one.get_global_rect()
		return rect.intersection(pane).get_area() > rect.get_area() / 2.0)


## In a wide window the columns leave the drawer to the margin, and Tab passes
## over nothing; in a narrow one it passes over what is under it, and never over
## the top bar's buttons.
func test_tab_passes_over_what_is_covered_and_only_that() -> void:
	for page: String in ["home", "calendar", "plans"]:
		var wide := await _open_with_drawer(page, Vector2i(2560, 1440))
		equal(_covered(wide), [], page + " at 2560: nothing is under it")
		var stage := await _open_with_drawer(page)
		var hidden := _covered(stage)
		var bar := stage.shell.get(&"_top_bar") as TopBar
		bar.coach_button.grab_focus()
		var seen := []
		for i in 80:
			stage.key(KEY_TAB)
			var focus := stage.gui_get_focus_owner()
			check(not focus in hidden, "%s: Tab onto what is covered: %s" % [page, focus])
			seen.append(focus)
		check(bar.coach_button in seen and bar.ride_button in seen, page + ": the bar's buttons")


func test_escape_closes_the_editor_first_and_then_the_drawer() -> void:
	var stage := await open()
	stage.shell.set_slide(0.0)
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	var editor: Dictionary = pages["sweet spot"].state.workout_editor.editor
	editor.is_changed = false
	editor.cancel.confirm_text = null
	stage.fixture.set_area("workout_editor", {"editor": editor})
	stage.shell.go("workouts")
	await stage.frames(3)
	stage.shell.toggle_coach(true)
	await stage.frames(5)
	stage.shell.show_editor()
	await stage.frames(8)
	var name_field := stage.shell.editor_dialog.find_child("Name", true, false) as LineEdit
	name_field.grab_focus()
	name_field.edit()
	name_field.clear()
	for pressed: bool in [true, false]:
		var key := InputEventKey.new()
		key.keycode = KEY_C
		key.unicode = "c".unicode_at(0)
		key.pressed = pressed
		stage.push_input(key, true)
	await stage.frames(3)
	equal(name_field.text, "c", "C types")
	check(stage.shell.coach_open, "and leaves the drawer")
	# Out of the field, then out of the editor.
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	if stage.shell.editor_dialog != null:
		stage.key(KEY_ESCAPE)
	stage.fixture.set_area("workout_editor", {"editor": null})
	await stage.frames(8)
	check(stage.shell.editor_dialog == null and stage.shell.coach_open, "the editor first")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(not stage.shell.coach_open, "then the drawer")
