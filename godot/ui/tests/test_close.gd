extends TestCase
## Closing the window: nothing is asked without a ride; with one, what becomes of
## it is the rider's to say.


func _at(progress: String) -> Array:
	var stage := await open()
	if progress:
		stage.fixture.start_ride(false)
		stage.fixture.hold()
		stage.fixture.show_snapshot(0, {"progress": progress})
	await stage.frames(5)
	var closed := [0]
	stage.shell.close_wanted.connect(func() -> void: closed[0] += 1)
	stage.shell.request_close()
	await stage.frames(3)
	return [stage, closed]


func _sent_acts(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("act")).map(
		func(c: Dictionary) -> Variant: return c.act.action)


func test_without_a_ride_it_closes_at_once() -> void:
	var at := await _at("")
	equal(at[1][0], 1, "closed")


func test_without_the_core_it_closes_at_once() -> void:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	stage.fixture.set_status("ended")
	await stage.frames(5)
	var closed := [0]
	stage.shell.close_wanted.connect(func() -> void: closed[0] += 1)
	stage.shell.request_close()
	equal(closed[0], 1, "nothing can be asked of it")


func test_in_a_ride_it_asks() -> void:
	for progress in ["riding", "paused", "paused_not_pedalling"]:
		var at := await _at(progress)
		var stage: Stage = at[0]
		equal(at[1][0], 0, progress + ": not yet")
		for words in ["Keep riding in the background", "Save ride", "Cancel"]:
			check(stage.find_text(words) != null, "%s: %s" % [progress, words])


func test_cancel_and_escape_keep_the_window() -> void:
	var at := await _at("riding")
	var stage: Stage = at[0]
	stage.press("Cancel")
	await stage.frames(3)
	check(stage.find_text("Keep riding in the background") == null, "the question is gone")
	stage.shell.request_close()
	await stage.frames(3)
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.find_text("Keep riding in the background") == null, "Escape too")
	equal(at[1][0], 0, "still open")
	equal(_sent_acts(stage), [], "nothing done to the ride")


func test_no_ride_key_acts_under_the_question() -> void:
	var at := await _at("riding")
	var stage: Stage = at[0]
	for code in [KEY_SPACE, KEY_UP, KEY_N, KEY_B, KEY_E, KEY_P]:
		stage.key(code)
	await stage.frames(3)
	equal(_sent_acts(stage), [], "nothing done to the ride")


func test_keeping_it_in_the_background_closes_and_leaves_the_ride() -> void:
	var at := await _at("riding")
	var stage: Stage = at[0]
	stage.press("Keep riding in the background")
	await stage.frames(3)
	equal(at[1][0], 1, "closed")
	equal(_sent_acts(stage), [], "nothing done to the ride")


func test_saving_closes_once_it_is_saved() -> void:
	var at := await _at("riding")
	var stage: Stage = at[0]
	stage.press("Save ride")
	await stage.frames(8)
	equal(_sent_acts(stage), ["save"], "saved")
	equal(at[1][0], 1, "then closed")


func test_a_refused_save_keeps_the_window() -> void:
	var at := await _at("riding")
	var stage: Stage = at[0]
	stage.fixture.fail_with = "The disk is full."
	stage.press("Save ride")
	await stage.frames(8)
	equal(at[1][0], 0, "still open")
	check(stage.texts().contains("The disk is full."), "and why is said")


func test_a_save_with_problems_keeps_the_window() -> void:
	var at := await _at("riding")
	var stage: Stage = at[0]
	stage.fixture.problems = ["The FIT file could not be written."]
	stage.press("Save ride")
	await stage.frames(8)
	equal(at[1][0], 0, "the rider reads it first")
	check(stage.texts().contains("The FIT file could not be written."), "what it is")


func test_a_finished_ride_is_saved_or_discarded() -> void:
	var at := await _at("finished")
	var stage: Stage = at[0]
	for words in ["Save ride", "Discard ride", "Cancel"]:
		check(stage.shell.closing_box != null and stage.find_text(words, stage.shell.closing_box) != null, words)
	(stage.find_text("Save ride", stage.shell.closing_box) as BaseButton).pressed.emit()
	await stage.frames(8)
	equal(_sent_acts(stage), ["save"], "saved")
	equal(at[1][0], 1, "then closed")


func test_discarding_a_finished_ride_is_asked_twice() -> void:
	var at := await _at("finished")
	var stage: Stage = at[0]
	(stage.find_text("Discard ride", stage.shell.closing_box) as BaseButton).pressed.emit()
	await stage.frames(3)
	equal(_sent_acts(stage), [], "not yet")
	await stage.frames(3)
	check(stage.texts().contains("This cannot be undone"), "the core's question")
	(stage.find_text("Discard ride", stage.shell.closing_box) as BaseButton).pressed.emit()
	await stage.frames(8)
	equal(_sent_acts(stage), ["discard"], "discarded")
	equal(at[1][0], 1, "then closed")


## Before the first stroke there is nothing to save: it can still be left, or
## discarded.
func test_a_ride_not_begun_cannot_be_saved() -> void:
	var at := await _at("ready")
	var stage: Stage = at[0]
	check((stage.find_text("Save ride", stage.shell.closing_box) as BaseButton).disabled, "refused")
	check(stage.texts().contains("Pedal to start the ride first"), "and why")
	stage.press("Discard ride")
	await stage.frames(8)
	equal(_sent_acts(stage), ["discard"], "nothing to ask about")
	equal(at[1][0], 1, "then closed")
