extends TestCase
## The page after a saved ride: the ride as `ride_review` has it, what the rider
## says of it, and the way on.

const RIDE := "01a29e96-9b40-7000-8000-000000000003"


static func offer(action: String, label: String, command: Variant, chosen := false) -> Dictionary:
	return {"action": action, "label": label, "command": command, "about_text": null, "confirm_text": null,
		"refused_text": null, "is_advised": false, "is_chosen": chosen}


## The fixtures' ride of 15 December, rated, with a question about Strava.
static func rated_ride() -> Dictionary:
	var said: Dictionary = Stage.Fixture.read("mockup.json").reviews[RIDE]
	var ride: Dictionary = (said.get("open", said) as Dictionary).duplicate(true)
	ride.feel_offers[1].is_chosen = true
	ride.effort_offers[5].is_chosen = true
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
	check(stage.find_text("Workouts") != null, "with the top bar")


func test_it_says_where_how_it_felt_stands_as_the_core_words_it() -> void:
	var stage := await open()
	var ride := rated_ride()
	ride.asks_to_upload = false
	ride.upload_text = "Uploaded to intervals.icu · 18:36"
	ride.annotation_state = "kept"
	ride.annotation_text = "intervals.icu has another feel (Poor) for this ride, which is kept there"
	stage.fixture.set_area("ride_review", {"stage": "open", "ride": ride, "problem_text": null})
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": RIDE, "problems": [], "offers": []}})
	await stage.frames(10)
	for words: String in [ride.upload_text, ride.annotation_text]:
		check(stage.texts().contains(words), "it shows %s" % words)


func test_what_he_says_is_sent_as_the_core_offers_it() -> void:
	var stage := await _at()
	check(stage.press("Normal"), "how it felt")
	check(stage.press("7"), "the effort")
	var note := (stage.shell.find_child("Note", true, false) as TextField).edit
	note.grab_focus()
	note.text = "Legs fine"
	note.text_submitted.emit(note.text)
	await stage.frames(3)
	equal(_sent(stage, "annotate_ride"), [{"id": RIDE, "annotation": {"feel": 3.0}},
		{"id": RIDE, "annotation": {"effort": 7.0}}, {"id": RIDE, "annotation": {"note": "Legs fine"}}], "sent")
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
	check(stage.press("Settings"), "the top bar")
	await stage.frames(8)
	equal(_sent(stage, "leave_ride").size(), 1, "left")
	equal(stage.shell.screen_name, "settings", "where he wanted to go")


func test_the_proposal_and_the_coach() -> void:
	var stage := await _at(Vector2i(1280, 720), "light")
	check(stage.press("Accept") or stage.press("Apply"), "the proposal")
	await stage.frames(3)
	equal(_sent(stage, "accept").size(), 1, "accepted")
	check(stage.press("Ask the coach about this ride"), "asked")
	await stage.frames(8)
	check(stage.shell.coach_open, "the coach")
	equal(stage.shell.screen_name, "ride", "still on the ride's page")
	equal(_sent(stage, "leave_ride").size(), 0, "and it is not let go")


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


## The end of a saved ride as a core said it: `after_ride` or `after_test`.
func _ended(said: String) -> Stage:
	var stage := await open(Vector2i(1280, 720))
	var saved: Dictionary = Stage.Fixture.read("mockup.json")[said]
	var ride: Dictionary = saved.ride_review.ride
	if saved.has("proposals"):
		stage.fixture.set_area("proposals", saved.proposals)
	stage.fixture.set_area("ride_review", saved.ride_review)
	stage.fixture.set_area("ride", {"over": {"title": "Ride saved", "ride": ride.id, "problems": [], "offers": []}})
	await stage.frames(12)
	return stage


func _chart_height(page: ScrollContainer) -> float:
	var plot := page.find_children("*", "Control", true, false).filter(
		func(node: Node) -> bool: return node is LineChart)
	return (plot[0] as LineChart).size.y


func test_a_saved_ride_fits_a_low_window() -> void:
	var stage := await _ended("after_ride")
	var page := stage.shell.find_child("Summary", true, false) as ScrollContainer
	check(stage.texts().contains("Publish to Strava?"), "with its question")
	check(not page.get_v_scroll_bar().visible, "no scrolling: %s of %s" % [
		(page.get_child(0) as Control).size.y, page.size.y])
	check(_chart_height(page) >= 70.0, "the chart keeps its least: %s" % _chart_height(page))


func test_where_the_page_scrolls_anyway_the_chart_is_higher() -> void:
	var stage := await _ended("after_test")
	var page := stage.shell.find_child("Summary", true, false) as ScrollContainer
	check(page.get_v_scroll_bar().visible, "the zones do not fit")
	equal(_chart_height(page), 110.0, "a chart to be read")
