extends TestCase
## The interface driven as a hand would drive it: the pointer at positions,
## clicks, the wheel and keys, at 100 % and 150 %. Nothing here calls a handler.

const ZOOMS := [100, 150]
## The smallest side of anything that is clicked, in design pixels.
const SMALLEST := 24.0

var _zoom := 100


func _open_at(zoom: int, screen := "home") -> Stage:
	var stage := await open()
	if zoom != 100:
		stage.fixture.set_setting("interface.zoom", zoom)
	_zoom = zoom
	if screen != "home":
		stage.shell.go(screen)
	await stage.frames(4)
	return stage


## The sweep is only worth something if the engine finds what lies on top.
func test_the_pointer_finds_what_covers_a_button() -> void:
	var stage := await _open_at(100)
	var button := stage.find_text("Ride", stage.shell.screen) as Control
	var middle := button.get_global_rect().get_center()
	_hover(stage, middle)
	equal(stage.gui_get_hovered_control(), button, "uncovered")
	var cover := ColorRect.new()
	cover.position = button.get_global_rect().position
	cover.size = button.size
	stage.shell.add_child(cover)
	await stage.frames()
	_hover(stage, middle + Vector2(1, 0))
	equal(stage.gui_get_hovered_control(), cover, "covered")


func test_home_buttons_are_where_they_are_drawn() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom)
		await _sweep(stage, stage.shell, "home")


func test_devices_and_settings_buttons_are_where_they_are_drawn() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom, "devices")
		stage.fixture.set_area("devices", DeviceStates.of("connected"))
		await stage.frames(5)
		await _sweep(stage, stage.shell, "devices")
		stage.shell.go("settings")
		await stage.frames(5)
		await _sweep(stage, stage.shell, "settings")


func test_the_workout_editor_buttons_are_where_they_are_drawn() -> void:
	var pages: Dictionary = JSON.parse_string(
		FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/editor.json"))
	for zoom in ZOOMS:
		for which: String in ["sweet spot", "repeat chosen", "problem"]:
			var stage := await _open_at(zoom)
			stage.fixture.set_area("workout_editor", pages[which].state.workout_editor)
			stage.shell.show_editor()
			await stage.frames(6)
			await _sweep(stage, stage.shell.editor_dialog, "editor, " + which)


func test_home_popovers_by_pointer_and_escape() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom, "calendar")
		for ridden in [true, false]:
			var what := "%s popover at %d %%" % ["ride's" if ridden else "session's", zoom]
			var card := _cards(stage, ridden)[-1] as Control
			await _click_on(stage, card)
			check(stage.shell.popover != null, "a click on a card opens the " + what)
			if not stage.shell.popover:
				continue
			await _sweep(stage, stage.shell.popover.get_node("Panel"), what)
			# Inside does nothing, beside it closes.
			await _click(stage, stage.shell.popover.get_node("Panel").get_global_rect().position + Vector2(6, 6))
			check(stage.shell.popover != null, "a click inside keeps the " + what)
			await _click(stage, Vector2(4, stage.shell.size.y / 2.0))
			check(stage.shell.popover == null, "a click beside closes the " + what)
			await _click_on(stage, _cards(stage, ridden)[-1])
			stage.key(KEY_ESCAPE)
			await stage.frames()
			check(stage.shell.popover == null, "Escape closes the " + what)


func test_coach_panel_typed_into_and_closed() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom)
		stage.fixture.chat().delay = 0.0
		var ask: Control = stage.find_text("Ask your coach…")
		await _click_on(stage, ask)
		var input := stage.gui_get_focus_owner() as GrowingField
		check(input != null, "the panel opens ready to type at %d %%" % zoom)
		if not input:
			continue
		for letter in "Hi":
			_type(stage, letter)
		equal(input.text, "Hi", "typed")
		stage.key(KEY_ENTER)
		await stage.frames(6)
		check(stage.texts().contains("Monday"), "Enter sends")
		await _sweep(stage, _panel(stage), "coach panel at %d %%" % zoom)
		stage.key(KEY_ESCAPE)
		await stage.frames()
		check(_panel(stage) == null, "Escape closes the coach panel at %d %%" % zoom)


func test_start_screen() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom)
		await _click_on(stage, stage.find_text("Ride", stage.shell.screen))
		equal(stage.shell.screen_name, "start", "a click on Ride")
		await stage.frames(4)
		await _sweep(stage, stage.shell, "before the ride")


func test_rider_screen_with_wheel_and_typing() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom)
		await _click_on(stage, stage.find_text("Settings"))
		await stage.frames(4)
		await _click_on(stage, stage.find_text("Rider"))
		equal(stage.shell.screen_name, "rider", "the tab")
		await stage.frames(4)
		await _sweep(stage, stage.shell, "rider")
		for scroll: ScrollContainer in stage.shell.screen.find_children("*", "ScrollContainer", true, false):
			scroll.scroll_vertical = 0
			await stage.frames()
			var bar := scroll.get_v_scroll_bar()
			if bar.max_value - bar.page < 1.0:
				continue
			_wheel(stage, scroll.get_global_rect().get_center())
			await stage.frames()
			check(scroll.scroll_vertical > 0, "the wheel scrolls the rider page at %d %%" % zoom)


func test_recover_screen() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom)
		stage.fixture.interrupt()
		await stage.frames(4)
		await _sweep(stage, stage.shell, "recover")
		await _click_on(stage, stage.find_text("Discard ride"))
		check(stage.find_text("Cancel") != null, "discarding is confirmed first")
		await _sweep(stage, stage.shell.screen, "recover, sure")


func test_ride_screen_by_keys_and_pointer() -> void:
	for zoom in ZOOMS:
		var stage := await _open_at(zoom)
		stage.fixture.start_ride(false)
		stage.fixture.hold()
		await stage.frames(6)
		stage.key(KEY_SPACE)
		await stage.frames(4)
		check(stage.find_text("Carry on") != null, "Space pauses at %d %%" % zoom)
		# The pause's own button: the ride's buttons, which the pointer has brought,
		# lie dimmed under it and say the same.
		var overlay: Node = stage.shell.screen.get(&"overlay")
		await _sweep(stage, stage.shell.screen, "paused ride")
		await _click_on(stage, stage.find_text("Carry on", overlay))
		await stage.frames(4)
		check(stage.find_text("Carry on") == null, "a click resumes at %d %%" % zoom)
		stage.key(KEY_ESCAPE)
		await stage.frames(4)
		check(stage.find_text("Carry on") != null, "Escape pauses")
		await _click_on(stage, stage.find_text("End ride", stage.shell.screen.get(&"overlay")))
		await stage.frames(4)
		check(stage.find_text("Save ride") != null, "End ride asks")
		await _sweep(stage, stage.shell.screen, "end of the ride")


## Tab goes through everything that can be pressed, and what has the focus is seen.
func test_tab_reaches_every_button_and_shows_where_it_is() -> void:
	for zoom in ZOOMS:
		for screen in ["home", "start", "rider", "settings", "devices"]:
			var stage := await _open_at(zoom, screen)
			var reached := {}
			for i in 200:
				stage.key(KEY_TAB)
				await stage.frames(1)
				var owner := stage.gui_get_focus_owner()
				if not owner or reached.has(owner):
					break
				reached[owner] = true
				await stage.frames(1)
				var where := "%s on %s at %d %%" % [_name(owner), screen, zoom]
				check(_seen(stage, owner).has_area(), "the focus is on screen: " + where)
				if owner is Button:
					check(not owner.get_theme_stylebox("focus") is StyleBoxEmpty, "the focus shows: " + where)
			var missed := PackedStringArray()
			for button: BaseButton in _buttons(stage.shell):
				if button.focus_mode == Control.FOCUS_ALL and not reached.has(button):
					missed.append(_name(button))
			check(missed.is_empty(), "Tab never reaches on %s at %d %%: %s" % [screen, zoom, ", ".join(missed)])


func test_enter_presses_what_has_the_focus() -> void:
	var stage := await _open_at(100)
	await _tab_to(stage, "Settings")
	stage.key(KEY_ENTER)
	await stage.frames(4)
	equal(stage.shell.screen_name, "settings", "Enter on a tab")
	await _tab_to(stage, "Rider")
	stage.key(KEY_ENTER)
	await stage.frames(4)
	equal(stage.shell.screen_name, "rider", "Enter on a title")


func _tab_to(stage: Stage, words: String) -> void:
	for i in 200:
		stage.key(KEY_TAB)
		await stage.frames(1)
		var owner := stage.gui_get_focus_owner()
		if owner is Button and (owner as Button).text == words:
			return


## Every button under `root` is what the pointer finds, at its middle and near
## each corner, and is large enough to be found.
func _sweep(stage: Stage, root: Node, what: String) -> void:
	for button: BaseButton in _buttons(root):
		if not is_instance_valid(button) or button.name == "Scrim":
			continue
		var where := "%s of %s at %d %%" % [_name(button), what, _zoom]
		check(minf(button.size.x, button.size.y) >= SMALLEST - 0.5, "large enough: %s is %s" % [where, button.size])
		await _bring_up(stage, button)
		var seen := _seen(stage, button)
		if not seen.has_area():
			check(false, "cannot be brought into view: " + where)
			continue
		var inner := seen.grow(-3.0)
		for point in [inner.get_center(), inner.position, inner.end,
				Vector2(inner.end.x, inner.position.y), Vector2(inner.position.x, inner.end.y)]:
			_hover(stage, point)
			var found := stage.gui_get_hovered_control()
			if not (found == button or (found and button.is_ancestor_of(found))):
				check(false, "%s is covered at %s by %s" % [where, point, _name(found) if found else "nothing"])
				break
		checks += 1


func _buttons(root: Node) -> Array:
	return root.find_children("*", "BaseButton", true, false).filter(
		func(b: BaseButton) -> bool: return b.is_visible_in_tree() and not b.disabled)


func _bring_up(stage: Stage, control: Control) -> void:
	var parent := control.get_parent()
	while parent:
		if parent is ScrollContainer:
			parent.ensure_control_visible(control)
			await stage.frames(1)
		parent = parent.get_parent()


## The part of a control that nothing cuts off.
func _seen(stage: Stage, control: Control) -> Rect2:
	var seen := control.get_global_rect().intersection(Rect2(Vector2.ZERO, Vector2(stage.size_2d_override)))
	var parent := control.get_parent()
	while parent is Control:
		if parent is ScrollContainer or (parent as Control).clip_contents:
			seen = seen.intersection(parent.get_global_rect())
		parent = parent.get_parent()
	return seen


func _name(control: Control) -> String:
	if control is Button and (control as Button).text:
		return "“%s”" % (control as Button).text
	if control is BaseButton and control.tooltip_text:
		return "“%s”" % control.tooltip_text
	return "%s %s" % [control.get_class(), control.name]


func _hover(stage: Stage, point: Vector2) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	var motion := InputEventMouseMotion.new()
	motion.position = point
	motion.global_position = point
	stage.push_input(motion, true)


func _click(stage: Stage, point: Vector2) -> void:
	stage.click(point)
	await stage.frames(4)


func _click_on(stage: Stage, control: Control) -> void:
	check(control != null, "there is something to click")
	if not control:
		return
	await _bring_up(stage, control)
	await _click(stage, _seen(stage, control).get_center())


func _wheel(stage: Stage, point: Vector2) -> void:
	_hover(stage, point)
	for pressed in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_WHEEL_DOWN
		event.position = point
		event.global_position = point
		event.pressed = pressed
		event.factor = 1.0
		stage.push_input(event, true)


func _type(stage: Stage, letter: String) -> void:
	for pressed in [true, false]:
		var event := InputEventKey.new()
		event.unicode = letter.unicode_at(0)
		event.keycode = OS.find_keycode_from_string(letter.to_upper())
		event.pressed = pressed
		stage.push_input(event, true)


func _cards(stage: Stage, ridden: bool) -> Array:
	return _buttons(stage.shell).filter(
		func(n: Node) -> bool: return n is SessionCard and ((n as SessionCard).card.get("ride") != null) == ridden)


func _panel(stage: Stage) -> Node:
	for node in stage.shell.find_children("*", "PanelContainer", true, false):
		if node.get("theme_type_variation") == "SidePanel" and (node as Control).is_visible_in_tree():
			return node
	return null
