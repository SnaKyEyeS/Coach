extends TestCase
## Boxes hold what is in them: a question grows with its words.

const QUESTION := "Stop following “Ronde van Vlaanderen 160 km”? Its 74 sessions that were not ridden leave the calendar. What was ridden stays."


func _ask(stage: Stage, words: String) -> void:
	var actions := PlanActions.new(stage.core, stage.shell)
	stage.shell.add_child(actions)
	actions.press(CoreTypes.Offer.new({"action": "unfollow", "label": "Stop following", "command": {},
		"refused_text": null, "confirm_text": words}), {"id": "x"})


func _buttons_inside(stage: Stage, of: String) -> void:
	var panel := stage.shell.popover.get(&"_panel") as Control
	var buttons := stage.shell.popover.find_children("*", "Button", true, false).filter(
		func(one: Button) -> bool: return one.text != "" and one.is_visible_in_tree())
	equal(buttons.size(), 2, "two answers, " + of)
	for button: Button in buttons:
		check(panel.get_global_rect().encloses(button.get_global_rect()),
			"%s inside %s, %s" % [button.get_global_rect(), panel.get_global_rect(), of])


func test_a_question_is_as_tall_as_its_words_at_every_size() -> void:
	for zoom: int in [100, 125, 150]:
		for window: Vector2i in [Vector2i(1280, 720), Vector2i(960, 600), Vector2i(1920, 1080)]:
			for words: String in [QUESTION, QUESTION + " " + QUESTION]:
				var stage := await open(window)
				stage.fixture.set_setting("interface.zoom", zoom)
				await stage.frames(6)
				_ask(stage, words)
				await stage.frames(8)
				_buttons_inside(stage, "%s at %d %%, %d letters" % [window, zoom, words.length()])


## The words may take another line after the box has been measured, and no one
## says that the least height changed: the box still follows what is laid out.
func test_a_question_follows_words_that_grow_unannounced() -> void:
	var stage := await open()
	_ask(stage, "Sure?")
	await stage.frames(6)
	var content := (stage.shell.popover.get(&"_gutter") as Control).get_child(0) as Control
	for one: Dictionary in content.minimum_size_changed.get_connections():
		if (one.callable as Callable).get_object() == stage.shell.popover:
			content.minimum_size_changed.disconnect(one.callable)
	(content.find_children("*", "Label", true, false)[0] as Label).text = QUESTION
	await stage.frames(8)
	_buttons_inside(stage, "grown")
