extends TestCase
## What the final core gives, over its golden states.


func _golden(area: String, phase: String) -> Dictionary:
	var states: Variant = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/states.json"))
	return states["%s, %s" % [area, phase]].state[area].duplicate(true)


func _button(stage: Stage, focus_key: String) -> BaseButton:
	for node in stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key and node.is_visible_in_tree():
			return node
	return null


func _sent(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has(name_of)).map(
		func(c: Dictionary) -> Variant: return c[name_of])


func test_the_question_after_connecting_cannot_be_missed() -> void:
	var stage := await open()
	var sync := _golden("sync", "asked about the calendar")
	var question: Dictionary = sync.question
	stage.fixture.set_area("sync", sync)
	await stage.frames(5)
	check(stage.shell.popover != null, "asked over the screen")
	var focused := stage.shell.get_viewport().gui_get_focus_owner()
	var advised: Array = question.offers.filter(func(o: Dictionary) -> bool: return o.is_advised)
	equal((focused as Button).text if focused is Button else "", advised[0].label, "no is chosen already")
	stage.key(KEY_ESCAPE)
	await stage.frames(3)
	check(stage.shell.popover == null, "closed")
	for screen in ["home", "settings", "rider"]:
		stage.shell.go(screen)
		await stage.frames(4)
		check(stage.shell.notices.visible and stage.texts().contains(question.text), screen + ": still asked")
	equal(_sent(stage, "set_setting"), [], "nothing answered for him")
	stage.shell.go("settings")
	await stage.frames(4)
	_button(stage, "question yes").pressed.emit()
	await stage.frames(3)
	equal(_sent(stage, "set_setting"), [{"key": "sync.calendar", "value": true}], "answered")
	sync.question = null
	stage.fixture.set_area("sync", sync)
	await stage.frames(5)
	check(not stage.texts().contains(question.text), "gone once answered")


func test_the_trainer_can_be_released_and_the_answer_is_said() -> void:
	var stage := await open()
	var devices := _golden("devices", "before the ride")
	var trainers: Array = devices.remembered.filter(func(d: Dictionary) -> bool: return d.release != null)
	equal(trainers.size(), 1, "the golden has one to release")
	stage.fixture.set_area("devices", devices)
	stage.shell.go("devices")
	await stage.frames(5)
	check(stage.texts().contains(trainers[0].release.text), "what it is for")
	_button(stage, "release " + str(trainers[0].address)).pressed.emit()
	await stage.frames(5)
	equal(_sent(stage, "release_trainer"), [{"address": str(trainers[0].address)}], "sent")
	check(stage.texts().contains("The trainer is free."), "the answer's sentence")


func _over(stage: Stage, title: String, ride: Variant, offers := []) -> void:
	var over := _golden("ride", "after the ride")
	over.over.title = title
	over.over.ride = ride
	over.over.offers = offers
	stage.fixture.set_area("ride", over)
	await stage.frames(5)


func test_the_fit_file_can_be_tried_again() -> void:
	var stage := await open()
	# The offer says that it can be, not the title.
	await _over(stage, "Ride saved, without its FIT file", "r1", [{"action": "make_file",
		"label": "Try the FIT file again", "command": {"make_fit_file": {"id": "r1"}}, "refused_text": null}])
	check(stage.texts().contains("Ride saved, without its FIT file"), "the core's title")
	stage.press("Try the FIT file again")
	await stage.frames(5)
	equal(_sent(stage, "make_fit_file"), [{"id": "r1"}], "sent")
	check(stage.texts().contains("The FIT file has been made."), "said")
	await _over(stage, "Ride saved", "r2")
	check(stage.find_text("Try the FIT file again") == null, "not offered otherwise")


func test_a_ride_that_could_not_be_saved_is_offered_at_once() -> void:
	var stage := await open()
	await _over(stage, "Ride not saved yet", null)
	check(stage.texts().contains("Ride not saved yet"), "the core's title")
	stage.fixture.interrupt()
	await stage.frames(3)
	stage.press("Back to the calendar")
	await stage.frames(10)
	equal(stage.shell.screen_name, "recover", "offered without a restart")
	check(stage.find_text("Carry on where it stopped") != null, "Carry on")


func test_the_pause_offers_what_the_core_offers() -> void:
	var stage := await open(Vector2i(1440, 900), "mockup", "ready")
	stage.fixture.start_ride(false)
	await stage.frames(10)
	stage.fixture.hold()
	for progress: String in ["paused", "paused_not_pedalling", "paused_trainer_lost"]:
		stage.fixture.show_snapshot(0, {"progress": progress})
		await stage.frames(5)
		check(stage.find_text("Carry on") != null, progress + ": go on")
		check(stage.find_text("End ride") != null, progress + ": End ride")
	# No offer, no button and no key.
	var setup: Dictionary = stage.core.object("ride_setup").ride.duplicate(true)
	setup.offers = setup.offers.filter(func(offer: Dictionary) -> bool: return offer.action != "go_on")
	stage.fixture.set_area("ride_setup", {"ride": setup})
	await stage.frames(8)
	check(stage.find_text("Carry on") == null, "nothing to go on with")
	check(not stage.texts().contains("Space"), "and no key for it")


func test_the_tool_line_is_worded_by_the_core() -> void:
	var stage := await open()
	var chat: CoachChat = stage.shell.chat
	var body := {"conversation": chat.get("conversation_id"), "call": "c", "tool": "propose"}
	stage.fixture.chat().delay = 0.0
	stage.press("How was last week?")
	await stage.frames(10)
	chat.ask("I can't ride on Friday.")
	await stage.frames(10)
	check(stage.texts().contains("Proposed a change"), "how it ended")
	check(not stage.texts().contains("waiting for you"), "not as under way")


## Every waiting and recent proposal of every golden state, as a card.
func test_a_card_shows_all_the_core_says_of_each_line() -> void:
	var stage := await open()
	var states: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/golden/states.json"))
	var fields := 0
	var workouts := 0
	for key: String in states:
		if not key.begins_with("proposals"):
			continue
		for list in ["pending", "recent"]:
			for proposal: Dictionary in states[key].state.proposals.get(list, []):
				var card := ProposalPanel.new(proposal, "coach")
				stage.shell.add_child(card)
				await stage.frames(1)
				var texts := "\n".join(card.find_children("*", "Label", true, false).map(func(l: Label) -> String: return l.text))
				for line: Dictionary in proposal.get("lines", []):
					for field: Dictionary in line.fields:
						fields += 1
						check(field.after == null or texts.contains(str(field.after)), "%s: %s" % [key, field.name])
					if line.workout != null and line.workout.after != null:
						workouts += 1
						check(texts.contains(str(line.workout.after.sentence)), "%s: the new workout" % key)
				for warning in proposal.get("warnings", []):
					check(texts.contains(str(warning)), "warning")
				for offer: Dictionary in proposal.get("offers", []):
					if offer.action == "undo" and offer.refused_text != null:
						check(texts.contains(str(offer.refused_text)), "why it cannot be undone")
				card.free()
	check(fields > 0 and workouts > 0, "the golden states have both (%d, %d)" % [fields, workouts])
