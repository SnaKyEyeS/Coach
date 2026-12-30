extends TestCase
## What the tests of the coach's drawer by an independent reader share. Not a
## test file itself.

const Summary := preload("res://ui/tests/test_summary.gd")
const DayCell := preload("res://ui/screens/plan_grid/day_cell.gd")


func _field(stage: Stage) -> GrowingField:
	for node: TextEdit in stage.shell.coach_panel.find_children("*", "TextEdit", true, false):
		if str(node.get_meta("focus_key", "")) == "coach message":
			return node
	return null


func _coach_button(stage: Stage) -> Button:
	for node: Button in stage.shell.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "coach" and node.is_visible_in_tree():
			return node
	return null


func _mark(stage: Stage) -> Control:
	return _coach_button(stage).get_node("Mark") as Control


func _shown(stage: Stage) -> bool:
	return stage.shell.coach_panel.is_visible_in_tree()


func _pane(stage: Stage) -> Rect2:
	return stage.shell.coach_panel.get_global_rect()


func _page(stage: Stage) -> Control:
	return stage.shell.screen.get_parent()


func _owner(stage: Stage) -> Control:
	return stage.shell.get_viewport().gui_get_focus_owner()


func _named(stage: Stage, name_of: String) -> Control:
	return stage.shell.screen.find_child(name_of, true, false) as Control


func _sends(stage: Stage) -> Array:
	return stage.fixture.chat().commands.filter(
		func(c: Variant) -> bool: return c is Dictionary and c.has("send")).map(
		func(c: Dictionary) -> Dictionary: return c.send)


func _plan_id(stage: Stage, name_of: String) -> String:
	for plan: Dictionary in stage.fixture.object_of("plan").plans:
		if plan.name == name_of:
			return str(plan.id)
	return ""


func _go(stage: Stage, to: String, args := {}) -> void:
	stage.shell.go(to, args)
	await stage.frames(8)


func _drawer(stage: Stage, open_it := true) -> void:
	stage.shell.toggle_coach(open_it)
	await stage.frames(6)


func _end(stage: Stage, outcome := "answered") -> void:
	var coach := stage.fixture.chat()
	coach._say({"turn_ended": {"conversation": coach.ID, "outcome": outcome, "usage": null}})
	await stage.frames(4)


## Leaves no change of the coach's waiting, which lights the button's dot by
## itself.
func _none_waits(stage: Stage) -> void:
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	proposals.pending = proposals.pending.filter(
		func(p: Dictionary) -> bool: return str(p.get("source", "")) != "coach")
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(4)


## A quiet coach: a turn that stays until the test ends it.
func _working(stage: Stage, question := "How was my week?") -> void:
	stage.fixture.chat().delay = 0.0
	stage.fixture.chat().script_name = "quiet"
	await _drawer(stage)
	stage.shell.chat.ask(question)
	await stage.frames(4)


func _type(stage: Stage, text: String) -> void:
	for letter in text:
		var event := InputEventKey.new()
		event.keycode = letter.to_upper().unicode_at(0) as Key
		event.unicode = letter.unicode_at(0)
		event.pressed = true
		stage.push_input(event, true)
	await stage.frames(3)


func _picture(stage: Stage, name_of: String) -> void:
	var to := OS.get_environment("COACH_REVIEW_PICTURES")
	if to.is_empty():
		return
	await stage.frames(3)
	RenderingServer.force_draw(false)
	stage.get_texture().get_image().save_png(to.path_join(name_of + ".png"))


## A day of the grid with a part under the drawer that takes a workout, as
## [day, point in that part]; empty if there is none.
func _day_under_the_drawer(stage: Stage) -> Array:
	for one: Node in stage.shell.screen.find_children("Day *", "Control", true, false):
		var seen := (one as Control).get_global_rect().intersection(_pane(stage))
		if seen.size.x > 8.0 and seen.size.y > 8.0 and (one as DayCell).takes({"workout": "x"}) \
				and seen.get_center().y < stage.shell.size.y - 120.0:
			return [one, seen.get_center()]
	return []


## Carries a workout of the library to `at` and holds it there.
func _carry_workout(stage: Stage, at: Vector2) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	stage.shell.screen.force_drag({"workout": "x"}, null)
	var motion := InputEventMouseMotion.new()
	motion.position = at
	motion.global_position = at
	motion.button_mask = MOUSE_BUTTON_MASK_LEFT
	stage.push_input(motion, true)
	await stage.frames(6)


func _let_go(stage: Stage, at: Vector2) -> void:
	var button := InputEventMouseButton.new()
	button.button_index = MOUSE_BUTTON_LEFT
	button.position = at
	button.global_position = at
	stage.push_input(button, true)
	await stage.frames(6)
