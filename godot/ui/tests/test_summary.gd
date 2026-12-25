extends TestCase
## The page after a saved ride: the ride as `ride_review` has it, what the rider
## says of it, and the way on.

const RIDE := "01a29e96-9b40-7000-8000-000000000003"


static func offer(action: String, label: String, command: Variant, chosen := false) -> Dictionary:
	return {"action": action, "label": label, "command": command, "about_text": null, "confirm_text": null,
		"refused_text": null, "is_advised": false, "is_chosen": chosen}


## The fixtures' ride of 15 December with what the core says for rating it.
static func rated_ride() -> Dictionary:
	var said: Dictionary = Stage.Fixture.read("mockup.json").reviews[RIDE]
	var ride: Dictionary = (said.get("open", said) as Dictionary).duplicate(true)
	var annotate := func(annotation: Dictionary) -> Dictionary:
		return {"annotate_ride": {"id": RIDE, "annotation": annotation}}
	var feels: Array = []
	var words := ["Strong", "Good", "Normal", "Poor", "Weak"]
	for i in words.size():
		feels.append(offer("rate_feel", words[i], annotate.call({"feel": i + 1}), i == 1))
	var efforts: Array = []
	for n in range(1, 11):
		efforts.append(offer("rate_effort", str(n), annotate.call({"effort": n}), n == 6))
	ride.merge({"feel_offers": feels, "effort_offers": efforts, "note_text": "",
		"effort_scale_text": "Effort, 1 (very easy) to 10 (maximal)",
		"note_offer": offer("write_note", "Note for yourself and the coach", null)}, true)
	ride.publication_question = {"text": "Publish to Strava?", "offers": [
		offer("keep_here", "Do not publish", {"note_publication": {"ride_id": RIDE, "is_published": false}}, true),
		offer("publish", "Prepare for Strava", {"prepare_strava_post": {"ride_id": RIDE}})]}
	ride.saved_text = "Saved on this computer · 18:35"
	return ride


## The stage at the end of that ride, the first pending proposal come of it.
static func finish(stage: Stage) -> void:
	var ride := rated_ride()
	ride.proposals = [stage.fixture.object_of("proposals").pending[0].id]
	stage.fixture.set_area("ride_review", {"stage": "open", "ride": ride, "problem_text": null})
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": RIDE, "problems": [], "offers": []}})


func _at(window := Vector2i(1440, 900), theme := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	finish(stage)
	await stage.frames(10)
	return stage


func _sent(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has(name_of)) \
		.map(func(command: Dictionary) -> Variant: return command[name_of])


func test_the_ride_is_shown_with_what_was_planned_and_the_bars() -> void:
	var stage := await _at()
	var ride := rated_ride()
	for words: String in ["Ride saved", ride.title, ride.facts_text, ride.planned.text, "Good",
			"Effort, 1 (very easy) to 10 (maximal)", "Publish to Strava?", "Saved on this computer · 18:35"]:
		check(stage.texts().contains(words), "it shows %s" % words)
	check(stage.shell.find_child("Summary", true, false) != null, "the page")
	check(stage.find_text("Devices") != null, "with the top bar")


func test_what_he_says_is_sent_as_the_core_offers_it() -> void:
	var stage := await _at()
	check(stage.press("Normal"), "how it felt")
	check(stage.press("7"), "the effort")
	var note := (stage.shell.find_child("Note", true, false) as TextField).edit
	note.grab_focus()
	note.text = "Legs fine"
	note.text_submitted.emit(note.text)
	await stage.frames(3)
	equal(_sent(stage, "annotate_ride"), [{"id": RIDE, "annotation": {"feel": 3}},
		{"id": RIDE, "annotation": {"effort": 7}}, {"id": RIDE, "annotation": {"note": "Legs fine"}}], "sent")
	equal(_sent(stage, "leave_ride"), [], "and the page stays")


func test_a_note_still_in_the_field_goes_with_done() -> void:
	var stage := await _at()
	var note := (stage.shell.find_child("Note", true, false) as TextField).edit
	note.grab_focus()
	note.text = "Half typed"
	check(stage.press("Done"), "done")
	await stage.frames(8)
	equal(_sent(stage, "annotate_ride"), [{"id": RIDE, "annotation": {"note": "Half typed"}}], "given once")
	equal(_sent(stage, "leave_ride").size(), 1, "left once")
	equal(stage.shell.screen_name, "home", "at the calendar")


func test_another_page_lets_the_ride_go_first() -> void:
	var stage := await _at()
	check(stage.press("Rider"), "the top bar")
	await stage.frames(8)
	equal(_sent(stage, "leave_ride").size(), 1, "left")
	equal(stage.shell.screen_name, "rider", "where he wanted to go")


func test_the_proposal_and_the_coach() -> void:
	var stage := await _at(Vector2i(1280, 720), "light")
	check(stage.press("Accept") or stage.press("Apply"), "the proposal")
	await stage.frames(3)
	equal(_sent(stage, "accept").size(), 1, "accepted")
	check(stage.press("Ask the coach about this ride"), "asked")
	await stage.frames(8)
	check(stage.shell.screen.get("coach_open") == true, "the coach")
	equal(_sent(stage, "leave_ride").size(), 1, "the ride is let go")


func test_rows_the_state_does_not_have_are_left_out() -> void:
	var stage := await open()
	var ride := rated_ride()
	for key: String in ["feel_offers", "effort_offers", "note_offer"]:
		ride.erase(key)
	stage.fixture.set_area("ride_review", {"stage": "open", "ride": ride, "problem_text": null})
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": RIDE, "problems": [], "offers": []}})
	await stage.frames(10)
	check(stage.shell.find_child("Summary", true, false) != null, "the page")
	check(not stage.texts().contains("HOW WAS IT?"), "no card of nothing")
