extends TestCase
## The home page in each of its layouts, and the coach panel on it.

const DayPopup := preload("res://ui/components/day_popup.gd")


## The home page as the fixtures have it in this layout.
func _home(layout := "plan", window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	stage.fixture.show_home(layout)
	await stage.frames(5)
	return stage


func _button(stage: Stage, key: String) -> BaseButton:
	for node in stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == key and (node as Control).is_visible_in_tree():
			return node
	return null


func _press(stage: Stage, key: String) -> void:
	var button := _button(stage, key)
	check(button != null, "there is " + key)
	if button:
		button.pressed.emit()
	await stage.frames(5)


func _primaries(stage: Stage) -> Array:
	return stage.shell.screen.find_children("*", "Button", true, false).filter(
		func(n: Node) -> bool: return (n as Button).theme_type_variation == "Primary").map(
		func(n: Node) -> String: return str(n.get_meta("focus_key", "")))


func test_with_a_plan_today_leads() -> void:
	var stage := await _home()
	var texts := stage.texts()
	for wanted in ["Friday 25 December", "Week 3 of 17 · 99 days to We Ride Flanders 160 km", "TODAY",
			"Sweet spot 3 × 12 min", "Ronde van Vlaanderen", "1 h 10 · estimated load 72",
			"GOALS", "in 101 days", "FITNESS", "Full chart ›",
			"FREE RIDE", "The Hairpins", "RACE", "The Holloway", "WORKOUT", "Sweet spot 3 × 10",
			"THIS WEEK", "2 h 20 of 6 h 00 planned · load 123 of 300", "Fri 25 · Today", "Rest",
			"COACH", "so Friday goes to " + Markdown.tie("3 × 12"), "1 proposed change ›", "Ask your coach…"]:
		check(texts.contains(wanted), wanted)
	check(not texts.contains("FTP test") and not texts.contains("No plan"), "nothing of the other layouts")
	equal(_primaries(stage), ["today " + stage.core.object("home").today.sessions[0].id],
		"one filled button: today's")


func test_today_s_ride_is_chosen_and_its_page_shown() -> void:
	var stage := await _home()
	var id: String = stage.core.object("home").today.sessions[0].id
	await _press(stage, "today " + id)
	equal(stage.fixture.sent[-1], {"choose": {"ride": {"session": id}}}, "the core's command")
	equal(stage.shell.screen_name, "start", "the page before the ride")
	check(stage.press("‹ Home"), "the way back")
	await stage.frames(4)
	equal(stage.shell.screen_name, "home", "home")


func test_a_tile_rides_what_was_ridden_last_where_it_was() -> void:
	for case in [["ride free", "free", "hairpins"], ["ride race", "race", "holloway"]]:
		var stage := await _home()
		await _press(stage, case[0])
		equal(stage.fixture.sent[-1], {"choose": {"ride": case[1], "place": {"world": case[2]}}}, case[0])
		equal(stage.shell.screen_name, "start", case[0])
		check(stage.shell.popover == null, "nothing over it")
		close()
	var stage := await _home()
	await _press(stage, "ride workout")
	equal(stage.fixture.sent[-1].choose.place, "numbers", "the workout on its own road")


func test_a_tile_offers_another() -> void:
	for kind in ["free", "race"]:
		var stage := await _home()
		await _press(stage, "choose " + kind)
		equal(stage.shell.screen_name, "start", "the page before the ride")
		var choices := stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("choose"))
		equal(choices.size(), 1, "chosen once")
		equal(choices[0].choose.ride, kind, "that kind")
		check(stage.shell.popover != null and stage.texts().contains("Choose a world"), "the picker is open")
		stage.key(KEY_ESCAPE)
		await stage.frames(4)
		# The page made anew does not open it again.
		stage.shell.go(stage.shell.screen_name, stage.shell._args)
		await stage.frames(4)
		check(stage.shell.popover == null, "only once")
		close()
	var stage := await _home()
	await _press(stage, "choose workout")
	equal(stage.shell.screen_name, "workouts", "the library")
	await stage.frames(3)
	check(stage.shell.screen.find_child("New", true, false) != null, "where a new one is made")


func test_without_a_workout_the_tile_says_so() -> void:
	var stage := await _home()
	var home: Dictionary = stage.core.object("home").duplicate(true)
	var workout: Dictionary = home.quick_starts[2]
	workout.merge({"title": "No workout yet", "facts_text": "", "note_text": null, "blocks": [], "ride": null},
		true)
	stage.fixture.set_area("home", home)
	await stage.frames(4)
	check(stage.texts().contains("No workout yet"), "said")
	check(_button(stage, "ride workout") == null, "nothing to ride")
	check(_button(stage, "choose workout") != null, "the library")


func test_without_a_plan_the_ways_into_a_ride_lead() -> void:
	var stage := await _home("none")
	var texts := stage.texts()
	for wanted in ["Ride", "No plan followed.", "FTP 190 W, set 7 Dec", "Last ridden Wed 23 Dec", "Saved race",
			"2 rides · 2 h 20 · 59 km · load 123", "FITNESS"]:
		check(texts.contains(wanted), wanted)
	check(not texts.contains("TODAY") and not texts.contains("GOALS"), "no plan's parts")
	equal(_primaries(stage), ["ride free"], "the kind ridden last is filled")
	await _press(stage, "ftp test")
	equal(stage.fixture.sent[-1], {"choose": {"ride": {"ftp_test": "ramp"}}}, "the test")
	equal(stage.shell.screen_name, "start", "its page")


func test_without_a_plan_the_coach_and_the_plans_are_near() -> void:
	var stage := await _home("none")
	check(stage.press("Ask the coach for a plan"), "asked")
	await stage.frames(4)
	equal(stage.shell.coach_open, true, "the panel opens")
	equal(stage.shell.chat.draft, "", "with nothing written for him")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	equal(stage.shell.coach_open, false, "Escape closes it")
	check(stage.press("Plans"), "the plans")
	await stage.frames(4)
	equal(stage.shell.screen_name, "plans", "there")


func test_a_first_start_welcomes_with_three_steps() -> void:
	var stage := await _home("first")
	var texts := stage.texts()
	for wanted in ["Welcome to Coach", "Connect a trainer to ride. The rest can wait.",
			"Connect a trainer", "Searching, none found yet", "Say who you are", "Weight and FTP not set",
			"No FTP yet?", "RIDE", "A flat one to start", "Targets need your FTP",
			"Tell me your goal and I'll plan it. Or just ride."]:
		check(texts.contains(wanted), wanted)
	check(not texts.contains("THIS WEEK"), "no week yet")
	equal(_primaries(stage), ["step trainer"], "the next step is filled")
	for case in [["step trainer", "devices"], ["step rider", "rider"], ["step ftp_test", "start"]]:
		stage.shell.go("home")
		await stage.frames(4)
		await _press(stage, case[0])
		equal(stage.shell.screen_name, case[1], case[0])


func test_a_rest_day_is_a_strip_and_the_ways_into_a_ride_lead() -> void:
	var stage := await _home("rest", Vector2i(1600, 1000))
	var texts := stage.texts()
	for wanted in ["TODAY", "Nothing planned today", "Rest day",
			"Tomorrow: Sweet spot 3 × 12 · 1 h 10", "All plans", "GOALS"]:
		check(texts.contains(wanted), wanted)
	equal(_primaries(stage), [], "nothing is filled")
	var strip := stage.shell.screen.find_child("TodayStrip", true, false) as Control
	check(strip.size.y < 60.0, "a line: %d" % strip.size.y)
	var tile := stage.shell.screen.find_child("Tile free", true, false) as Control
	check(tile.size.y > 300.0, "the pictures have the space: %d" % tile.size.y)


func test_a_low_window_says_the_goals_in_the_heading_of_a_rest_day() -> void:
	var stage := await open(Vector2i(1280, 720))
	stage.fixture.show_home("rest")
	var home: Dictionary = stage.fixture.object_of("home").duplicate(true)
	home.goals_line_text = "Week 3 of 17 · Hill climb in 39 days · Ronde in 101 days"
	stage.fixture.set_area("home", home)
	# With nothing to draw, the fitness card asks for no room beside the goals.
	stage.fixture.show_fitness("no_rides")
	await stage.frames(6)
	var texts := stage.texts()
	check(texts.contains("Hill climb in 39 days"), "the line")
	check(not texts.contains("GOALS"), "not twice")
	await _press(stage, "all plans")
	equal(stage.shell.screen_name, "plans", "the way to them")


func test_a_low_window_says_the_goals_in_the_heading_beside_a_session() -> void:
	var stage := await open(Vector2i(1280, 720))
	stage.fixture.show_home("plan")
	await stage.frames(6)
	var texts := stage.texts()
	var line := str(stage.core.object("home").goals_line_text)
	check(texts.contains(line) and not texts.contains("GOALS"), "in the heading: " + line)
	check(_button(stage, "all plans") != null, "with the way to the plans")


func test_a_ride_s_pop_up_offers_to_ride_it_again() -> void:
	var stage := await _home()
	await _press(stage, "day 2026-12-21")
	var offer: Dictionary = stage.core.object("review").open.again
	await _press(stage, "ride again")
	equal(stage.fixture.sent.filter(func(sent: Dictionary) -> bool: return sent.has("choose")),
		[offer.command], "the core's command")
	equal(stage.shell.screen_name, "start", "and its page")
	check(stage.shell.popover == null, "nothing over it")


func test_a_ride_that_cannot_be_ridden_again_offers_nothing() -> void:
	var stage := await _home()
	await _press(stage, "day 2026-12-21")
	var review: Dictionary = stage.core.object("review").duplicate(true)
	review.open.again = null
	stage.fixture.set_area("review", review)
	await stage.frames(6)
	check(_button(stage, "ride again") == null, "no button")


func test_a_day_of_several_offers_it_beside_open() -> void:
	var stage := await _home("two")
	var home: Dictionary = stage.fixture.object_of("home")
	var days: Array = home.week.days
	var cards: Array = days[0].calendar_day.cards + days[4].calendar_day.cards
	DayPopup.open(stage.shell, stage.core, str(days[0].heading_text), cards, days[0].entries + days[4].entries)
	await stage.frames(5)
	var id := str(cards[0].ride)
	var open_button := _button(stage, "open " + id)
	var again := _button(stage, "again " + id)
	check(open_button != null and again != null, "both")
	if open_button and again:
		equal(again.size.y, open_button.size.y, "as high")
		equal(again.global_position.y, open_button.global_position.y, "beside it")
	await _press(stage, "again " + id)
	equal(stage.fixture.sent[-1], days[0].entries[0].again.command, "the core's command")
	equal(stage.shell.screen_name, "start", "and its page")


func test_a_skipped_session_says_so_in_the_strip() -> void:
	var stage := await _home()
	var home: Dictionary = stage.fixture.object_of("home").duplicate(true)
	home.week.days[4].status_text = "Skipped"
	home.week.days[4].facts_text = "1 h 10"
	stage.fixture.set_area("home", home)
	await stage.frames(6)
	var day := _button(stage, "day 2026-12-25")
	var said := stage.find_text("Skipped", day) as Label
	check(said != null, "said on its day")
	equal(said.get_theme_color("font_color"), Tokens.c("warning"), "as the calendar says it")


func test_two_sessions_each_have_their_button() -> void:
	var stage := await _home("two")
	var sessions: Array = stage.core.object("home").today.sessions
	var texts := stage.texts()
	for wanted in ["2 sessions · 2 h 10", "Tempo 2 × 16", "Spring Hills Gran Fondo"]:
		check(texts.contains(wanted), wanted)
	equal(_primaries(stage), ["today " + sessions[0].id], "the first leads")
	await _press(stage, "today " + sessions[1].id)
	equal(stage.fixture.sent[-1], {"choose": {"ride": {"session": sessions[1].id}}}, "the second can be ridden")


func test_a_session_already_ridden_is_marked_and_opens_its_ride() -> void:
	var stage := await _home("done")
	var session: Dictionary = stage.core.object("home").today.sessions[0]
	check(stage.texts().contains("Done"), "marked")
	equal(_primaries(stage), [], "nothing is filled")
	await _press(stage, "today " + session.id)
	equal(stage.fixture.sent[-1], {"open_ride": {"id": session.offer.command.open_ride.id}}, "its ride")
	check(stage.shell.popover != null, "in its pop-up")


func test_the_week_and_the_goals_open_what_they_show() -> void:
	var stage := await _home()
	await _press(stage, "day 2026-12-21")
	check(stage.shell.popover != null and stage.fixture.sent[-1].has("open_ride"), "a ridden day")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	equal(stage.fixture.sent[-1], {"close_ride": null}, "let go")
	await _press(stage, "day 2026-12-27")
	check(stage.shell.popover != null and stage.find_text("Skip", stage.shell.popover) != null, "a planned one")
	stage.key(KEY_ESCAPE)
	await stage.frames(4)
	check(_button(stage, "day 2026-12-22") == null, "an empty day is no button")
	await _press(stage, "goal " + stage.core.object("home").goals[0].plan)
	equal(stage.shell.screen_name, "plan", "the goal's plan")
	stage.shell.go("home")
	await stage.frames(4)
	await _press(stage, "all plans")
	equal(stage.shell.screen_name, "plans", "all of them")


func test_a_day_with_two_opens_both_in_one_pop_up() -> void:
	var stage := await _home("two")
	var cards: Array = stage.core.object("home").week.days[4].calendar_day.cards
	await _press(stage, "day 2026-12-25")
	equal(stage.shell.screen_name, "home", "no other page")
	var popup := stage.shell.popover
	check(popup != null and stage.find_text("Friday 25 December", popup) != null, "the day's pop-up")
	for card: Dictionary in cards:
		check(stage.find_text(str(card.title), popup) != null, "lists " + str(card.title))
		check(_button(stage, "ride " + str(card.session)) != null, "with its Ride")
		check(_button(stage, "skip " + str(card.session)) != null, "and Skip")
	check(stage.find_text("Move", popup) == null, "nothing to move it with")
	await _press(stage, "skip " + str(cards[1].session))
	equal(stage.fixture.sent[-1], {"skip_session": {"id": cards[1].session}}, "that one")
	check(stage.shell.popover == null, "and closed")


func test_the_coach_s_change_is_undone_from_the_row() -> void:
	var stage := await _home()
	var home: Dictionary = stage.core.object("home").duplicate(true)
	home.coach.line.offers = [{"action": "undo", "label": "Undo", "command": {"undo": {"id": "x"}},
		"refused_text": null, "confirm_text": null, "about_text": null, "is_advised": false, "is_chosen": false}]
	stage.fixture.set_area("home", home)
	await stage.frames(4)
	await _press(stage, "coach undo")
	equal(stage.fixture.sent[-1], {"undo": {"id": "x"}}, "the core's command")


func test_the_keyboard_reaches_a_tile_and_keeps_its_place() -> void:
	var stage := await _home()
	var ride := _button(stage, "ride race")
	ride.grab_focus()
	stage.fixture.set_area("home", stage.core.object("home").duplicate(true))
	stage.shell.screen.refresh()
	await stage.frames(3)
	check(_button(stage, "ride race").has_focus(), "kept over a rebuild")
	stage.key(KEY_ENTER)
	await stage.frames(5)
	equal(stage.shell.screen_name, "start", "Enter rides")


## At the design's size everything is in the window, in every layout.
func test_every_layout_fits_a_720_window() -> void:
	for layout in ["plan", "done", "two", "rest", "none", "first"]:
		var stage := await _home(layout, Vector2i(1280, 720))
		var scroll: ScrollContainer = stage.shell.screen.get_child(0)
		var content: Control = scroll.get_child(0)
		check(content.size.y <= scroll.size.y + 0.5, "%s: %d high in %d" % [layout, content.size.y, scroll.size.y])
		check(content.get_combined_minimum_size().x <= scroll.size.x + 0.5,
			"%s: %d wide in %d" % [layout, content.get_combined_minimum_size().x, scroll.size.x])
		close()


func test_a_narrow_window_stacks_the_page() -> void:
	for layout in ["plan", "none", "first", "two"]:
		var stage := await _home(layout, Vector2i(900, 700))
		var tiles: Array = ["free", "race"].map(
			func(kind: String) -> Control: return stage.shell.screen.find_child("Tile " + kind, true, false))
		check(tiles[1].global_position.y > tiles[0].global_position.y, "%s: tiles under each other" % layout)
		var content: Control = stage.shell.screen.get_child(0).get_child(0)
		check(content.get_combined_minimum_size().x <= 900.5, "%s: no wider than the window" % layout)
		close()


func test_coach_panel_streams_and_offers_a_proposal() -> void:
	var stage := await open()
	stage.fixture.chat().delay = 0.0
	stage.press("Ask your coach…")
	await stage.frames()
	check(stage.texts().contains(Markdown.tie("3 × 10") + " went as planned"), "the panel opens the last conversation")
	stage.shell.chat.ask("I can't ride on Friday.")
	await stage.frames()
	var texts := stage.texts()
	check(texts.contains("Monday") and not texts.contains("**"), "the answer as rich text")
	check(texts.contains("Answer…"), "the proposal")
	check(stage.press("Apply"), "Apply")
	await stage.frames()
	equal(stage.fixture.sent[-1].keys()[0], "accept", "accepted")
	check(stage.texts().contains("Applied."), "and says so")
	stage.key(KEY_ESCAPE)
	await stage.frames()
	check(not stage.shell.coach_open, "Escape closes it")


## The panel open, with the coach playing `script`, and a question asked.
func _asked(script: String, readiness := "ready") -> Stage:
	var stage := await open()
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.script_name = script
	coach.readiness = readiness
	stage.press("Ask your coach…")
	await stage.frames(4)
	if readiness == "ready":
		stage.shell.chat.ask("I can't ride on Friday.")
		await stage.frames(4)
	return stage


func test_the_coach_is_checked_when_the_panel_opens() -> void:
	for kind in ["not_installed", "not_logged_in"]:
		var stage := await _asked("answer", kind)
		var coach := stage.fixture.chat()
		check("check_status" in coach.commands, "check_status is told")
		await stage.frames(4)
		var texts := stage.texts()
		var told := "Install it" if kind == "not_installed" else "Not signed in"
		var offered := "Look again" if kind == "not_installed" else "Sign in"
		check(stage.find_text(offered) != null and texts.count(told) == 1, "%s: the card's words, once" % kind)
		check(stage.find_text("How to install it") != null or kind != "not_installed", "%s: the card's link" % kind)
		check((stage.find_text("→") as BaseButton).disabled, "nothing can be sent")
		coach.readiness = "ready"
		# Signed out, the coach is looked at again when the drawer is opened anew.
		if kind == "not_installed":
			stage.press(offered)
		else:
			stage.shell.toggle_coach(false)
			stage.shell.toggle_coach(true)
		await stage.frames(6)
		check(stage.find_text(offered) == null and not (stage.find_text("→") as BaseButton).disabled, "and then it can")


func test_what_a_waiting_proposal_would_do_unfolds() -> void:
	var stage := await _asked("waiting")
	await stage.frames(3)
	check(stage.press("See what it changes"), "the details are offered")
	await stage.frames()
	var texts := stage.texts()
	check(texts.contains("Sweet spot 3 × 12") and texts.contains("was Fri 25 Dec"), "the sessions")
	check(texts.contains("7 h 00 · load 325"), "the week as it would be")
	check(stage.press("Hide the details"), "and fold again")


func test_a_failure_offers_its_remedy() -> void:
	var stage := await _asked("no_model")
	var before := stage.fixture.sent.size()
	check(stage.press("Sonnet") or stage.press("sonnet"), "the models are offered")
	await stage.frames()
	check(stage.fixture.sent.size() > before and stage.fixture.sent[-1].has("set_setting"), "and chosen")
	stage = await _asked("no_plan")
	check(stage.texts().contains("billing"), "words where the app can do nothing")


func test_the_panel_shows_its_end() -> void:
	var stage := await open()
	stage.fixture.set_setting("interface.zoom", 150)
	stage.fixture.chat().delay = 0.0
	stage.press("Ask your coach…")
	await stage.frames()
	stage.fixture.chat().readiness = "not_logged_in"
	stage.shell.chat.ask("I can't ride on Friday.")
	await stage.frames()
	stage.shell.chat.check()
	await stage.frames(8)
	var button := stage.find_text("Sign in")
	var parent := button.get_parent() if button else null
	while parent and not parent is ScrollContainer:
		parent = parent.get_parent()
	var scroll := parent as ScrollContainer
	check(scroll != null and scroll.get_global_rect().grow(1).encloses(button.get_global_rect()),
		"what was said last is in view")


func test_a_coach_that_stops_is_said_once() -> void:
	var stage := await _asked("waiting")
	stage.fixture.coach_stops()
	await stage.frames(6)
	var said := stage.shell.coach_panel.find_children("*", "Label", true, false).filter(
		func(n: Label) -> bool: return n.is_visible_in_tree() and n.text.contains("chat stopped unexpectedly"))
	equal(said.size(), 1, "once in the panel")
	check(not stage.shell.chat.is_busy, "no answer is waited for")
	check(stage.find_text("Send again") == null, "sending again would not help")
	check((stage.find_text("→") as BaseButton).disabled, "nothing can be sent")
	stage.press("Start it again")
	await stage.frames(5)
	equal(stage.fixture.restarted, ["chat"] as Array[String], "the host is asked")
	check(not stage.texts().contains("stopped unexpectedly"), "and it is over when the core says so")
	stage.fixture.coach_stops()
	await stage.frames(5)
	stage.press_cross("Close the coach panel")
	await stage.frames()
	check(stage.texts().contains("chat stopped unexpectedly"), "and on the home card, the panel closed")


func _signed_out() -> Stage:
	var stage := await _asked("answer", "not_logged_in")
	await stage.frames(4)
	return stage


func test_signing_in_from_the_panel() -> void:
	var stage := await _signed_out()
	var card := stage.shell.chat.card().duplicate(true)
	card.status_text = "The core's words for a coach signed out."
	stage.shell.chat.providers = {"chosen": card.id, "cards": [card], "words": stage.shell.chat.providers.words}
	stage.shell.chat.cards_changed.emit()
	stage.shell.chat.changed.emit()
	await stage.frames(4)
	check(stage.texts().contains("The core's words"), "the card's words are shown")
	stage.press("Sign in")
	await stage.frames(5)
	check(stage.texts().contains("https://claude.example/oauth?state=abc"), "the address can be read")
	stage.press("Cancel")
	await stage.frames(5)
	check(stage.texts().contains("You cancelled the sign-in."), "cancelling is said")
	stage.press("Sign in")
	await stage.frames(5)
	stage.shell.chat.code_draft = "wrong"
	stage.press("Send code")
	await stage.frames(8)
	check(stage.texts().contains("still not signed in"), "a wrong code is said")
	stage.press("Sign in")
	await stage.frames(5)
	stage.shell.chat.code_draft = "right-code"
	stage.press("Send code")
	await stage.frames(8)
	check(stage.texts().contains("You are signed in."), "and so is success")
	check(stage.find_text("Sign in") == null, "nothing keeps the coach away")


func test_an_answer_can_be_stopped() -> void:
	var stage := await _asked("quiet")
	check(stage.texts().contains("Starting"), "it waits")
	check(stage.press("Stop"), "Stop")
	await stage.frames()
	equal(stage.fixture.chat().commands[-1], "cancel", "cancel is told")
	check(stage.texts().contains("You stopped the answer."), "and said")
	check(stage.find_text("Stop") == null, "Send is back")


func test_a_proposal_waits_while_the_coach_waits() -> void:
	var stage := await _asked("waiting")
	var texts := stage.texts()
	check(texts.contains("Waiting for your answer"), "the line says who is waited for")
	check(texts.contains("Answer…") and texts.contains("Decline"), "with its answers")


func test_a_change_made_freely_can_be_undone() -> void:
	var stage := await _asked("free")
	check(stage.texts().contains("Done by your coach."), "shown as done")
	check(stage.press("Undo"), "Undo")
	await stage.frames(4)
	equal(stage.fixture.sent[-1].keys()[0], "undo", "undo is sent")
	check(stage.texts().contains("Undone"), "and shown")


func test_a_failure_is_said_once_and_can_be_retried() -> void:
	var stage := await _asked("usage_limit")
	equal(stage.texts().count("reached the limit"), 1, "once")
	stage.fixture.chat().script_name = "answer"
	check(stage.press("Send again"), "Send again")
	await stage.frames(4)
	check(stage.texts().contains("Monday"), "it answers")


func test_missed_events_are_made_good_by_reading_again() -> void:
	var stage := await _asked("answer")
	var coach := stage.fixture.chat()
	coach.commands.clear()
	stage.fixture.events_missed.emit()
	await stage.frames(4)
	equal(coach.commands[0].keys()[0], "open", "the conversation is read again")
	check(not stage.shell.chat.is_busy, "nothing is left waiting")


func test_the_line_says_he_waits_and_goes_when_the_answer_is_there() -> void:
	var stage := await _asked("waiting")
	check(stage.texts().contains("Waiting for your answer"), "as it waits")
	stage = await _asked("answer")
	check(not stage.texts().contains("Waiting for your") and not stage.texts().contains("Proposed a change"),
		"nothing of it once answered")


func test_a_limit_says_when_and_a_fault_of_the_service_can_be_tried_again() -> void:
	var stage := await _asked("usage_limit")
	check(stage.texts().contains("You can ask again after Wed 23 Dec, 07:53."), "the core's moment")
	check(stage.find_text("Send again") != null, "and the question can go again")
	stage = await _asked("service")
	var before := stage.fixture.chat().commands.size()
	check(stage.press("Try again"), "the core's offer")
	await stage.frames(4)
	check(stage.fixture.chat().commands.size() > before, "asked again")


func test_the_mark_leads_home_from_every_page() -> void:
	var stage := await _home()
	for page in ["calendar", "plans", "workouts", "settings", "start"]:
		stage.shell.go(page)
		await stage.frames(5)
		await _press(stage, "home")
		equal(stage.shell.screen_name, "home", "from " + page)


func test_the_app_opens_on_the_home_page() -> void:
	var stage := await open(Vector2i(1280, 720))
	equal(stage.shell.screen_name, "home", "what is shown first")


func test_each_of_two_in_the_pop_up_has_its_own_figures_and_profile() -> void:
	var stage := await _home("two")
	var day: Dictionary = stage.core.object("home").week.days[4]
	await _press(stage, "day 2026-12-25")
	var popup := stage.shell.popover
	var shown := popup.find_children("*", "ProfileView", true, false)
	equal(shown.size(), 2, "a profile each")
	for i in 2:
		check(stage.find_text(str(day.entries[i].facts_text), popup) != null, "says " + day.entries[i].facts_text)
		check(stage.find_text(str(day.entries[i].plan_name), popup) != null, "of " + day.entries[i].plan_name)
		equal((shown[i] as ProfileView).blocks.size(), day.calendar_day.cards[i].blocks.size(), "its own profile")
		check(stage.find_text(str(day.calendar_day.cards[i].facts_text), popup) == null, "without the date")
	check(day.entries[0].facts_text != day.entries[1].facts_text, "two different sessions")
	check(day.calendar_day.cards[0].blocks.size() != day.calendar_day.cards[1].blocks.size(), "and shapes")
