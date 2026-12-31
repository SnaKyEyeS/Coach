extends TestCase
## A try-out of the card that asks about rides and sessions: the keyboard and
## what lies over it.

const Questions := preload("res://ui/dev/link_states.gd")


func _asked(several := false) -> Stage:
	var stage := await open(Vector2i(1440, 900), "mockup", "ready", "dark")
	stage.shell.go("calendar")
	await stage.frames(6)
	stage.fixture.set_area("link_question", Questions.question(several))
	await stage.frames(6)
	return stage


func _key(stage: Stage, code: Key, shift := false) -> void:
	for pressed: bool in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.physical_keycode = code
		event.shift_pressed = shift
		event.pressed = pressed
		stage.push_input(event, true)
	await stage.frames(2)


## Tabs until the card has the keyboard; false if it never does.
func _tab_to_card(stage: Stage, most := 200) -> bool:
	for i in most:
		await _key(stage, KEY_TAB)
		var held := stage.gui_get_focus_owner()
		if held and stage.shell.link_card.is_ancestor_of(held):
			return true
	return false


func test_the_keyboard_reaches_the_card_and_presses_it() -> void:
	var stage := await _asked()
	check(await _tab_to_card(stage), "Tab comes to the card")
	for i in 4:
		var held := stage.gui_get_focus_owner() as Button
		if held and held.text == "Link":
			break
		await _key(stage, KEY_TAB)
	var link := stage.gui_get_focus_owner() as Button
	check(link != null and link.text == "Link", "Link has it: %s" % stage.gui_get_focus_owner())
	var from := stage.fixture.sent.size()
	await _key(stage, KEY_ENTER)
	await stage.frames(4)
	equal(stage.fixture.sent.slice(from), [Questions.question(false).question.link.command], "Enter")


func test_a_tick_keeps_the_keyboard_when_the_card_is_made_again() -> void:
	var stage := await _asked(true)
	var box := stage.shell.link_card.find_children("*", "CheckBox", true, false)[1] as CheckBox
	box.grab_focus()
	var key: Variant = box.get_meta("focus_key")
	var changed: Dictionary = Questions.question(true).question.duplicate(true)
	changed.rows[1].is_ticked = true
	changed.link.label = "Link 3"
	stage.fixture.set_area("link_question", {"question": changed})
	await stage.frames(6)
	var held := stage.gui_get_focus_owner()
	check(held is CheckBox and held.get_meta("focus_key") == key, "the same tick has it: %s" % held)


func test_under_a_pop_up_the_card_is_neither_pressed_nor_tabbed_to() -> void:
	var stage := await _asked()
	var link: Button
	for node in stage.shell.link_card.find_children("*", "Button", true, false):
		if (node as Button).text == "Link":
			link = node
	var at := middle_of(link)
	var review: Dictionary = Questions.linked_review()
	var layer := preload("res://ui/components/session_popover.gd").popover(review, str(review.open.id))
	stage.shell.open_popover(layer)
	await stage.frames(8)
	check(not await _tab_to_card(stage, 40), "Tab stays in the pop-up")
	var from := stage.fixture.sent.size()
	pointer(stage, at)
	await stage.frames(2)
	pointer(stage, at, true)
	pointer(stage, at, false)
	await stage.frames(4)
	equal(stage.fixture.sent.slice(from), [], "a press where Link was does not link")
