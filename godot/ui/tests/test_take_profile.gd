extends TestCase
## The rider's figures taken from intervals.icu at his press.


func _offer(label := "Take from intervals.icu", refused: Variant = null) -> Dictionary:
	return {"action": "take_profile", "label": label, "command": {"pull_profile": null},
		"refused_text": refused, "confirm_text": null, "about_text": null, "is_advised": false,
		"is_chosen": false}


func _rider_page(offer: Variant, window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
	sync.take_profile = offer
	stage.fixture.set_area("sync", sync)
	stage.shell.go("rider")
	await stage.frames(5)
	stage.fixture.sent.clear()
	return stage


func _button(stage: Stage) -> Button:
	return stage.shell.screen.find_child("TakeProfile", true, false) as Button


func test_the_button_sends_the_core_s_command_and_shows_it_working() -> void:
	var stage := await _rider_page(_offer())
	var button := _button(stage)
	check(button.visible and button.text == "Take from intervals.icu", "offered")
	check(button.get_global_rect().end.x <= 1440.0, "inside the window")
	var card := stage.find_text("Birth year") as Control
	var at := card.get_global_rect()
	button.pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent, [{"pull_profile": null}], "the offer's command")
	var sync: Dictionary = stage.fixture.object_of("sync").duplicate(true)
	sync.take_profile = _offer("Reading intervals.icu…", "Being read now.")
	stage.fixture.set_area("sync", sync)
	await stage.frames(3)
	check(_button(stage) == button and button.disabled and button.text == "Reading intervals.icu…",
		"it says so, on the same page")
	equal(card.get_global_rect(), at, "nothing moved")


func test_without_an_account_there_is_no_button() -> void:
	var stage := await _rider_page(null)
	check(not _button(stage).visible, "not shown")


func test_a_refusal_is_said() -> void:
	var stage := await _rider_page(_offer())
	stage.fixture.fail_with = "No connection."
	var said: Array = []
	stage.core.failed.connect(func(why: String) -> void: said.append(why))
	_button(stage).pressed.emit()
	await stage.frames(3)
	equal(said, ["No connection."], "in the core's words")
