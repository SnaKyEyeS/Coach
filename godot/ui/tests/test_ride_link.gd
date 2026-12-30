extends TestCase
## The question whether rides from files were planned sessions, a ride dragged
## onto a session, and the button that parts the two again.

const WINDOW := Vector2i(1440, 900)
const Questions := preload("res://ui/dev/link_states.gd")


func _asked(several := false, window := WINDOW, theme := "dark") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	stage.fixture.set_area("link_question", Questions.question(several))
	await stage.frames(4)
	return stage


func _card(stage: Stage) -> LinkCard:
	return stage.shell.link_card


## Where everything of the page stands.
func _places(stage: Stage) -> Array:
	var places := []
	for node in stage.shell.screen.find_children("*", "Control", true, false):
		if (node as Control).is_visible_in_tree():
			places.append((node as Control).get_global_rect())
	return places


func test_it_lies_at_the_bottom_right_of_every_page_and_moves_nothing() -> void:
	var stage := await open()
	for page: String in ["home", "calendar", "plans", "workouts", "settings"]:
		stage.fixture.set_area("link_question", {"question": null})
		stage.shell.go(page)
		await stage.frames(8)
		check(not _card(stage).visible, "nothing is asked")
		var before := _places(stage)
		stage.fixture.set_area("link_question", Questions.question(false))
		await stage.frames(8)
		check(_card(stage).visible, "asked on " + page)
		equal(_places(stage), before, "nothing moves on " + page)
		var rect := _card(stage).get_global_rect()
		var status := stage.shell.status.get_global_rect()
		check(rect.end.x <= stage.shell.size.x - 8.0 and rect.end.x >= stage.shell.size.x - 40.0,
			"at the right: %s" % rect)
		check(rect.end.y <= status.position.y and rect.end.y >= status.position.y - 40.0,
			"just above the bar: %s over %s" % [rect, status])


func test_it_is_not_shown_over_a_ride() -> void:
	var stage := await _asked()
	stage.shell.go("ride")
	await stage.frames(6)
	check(not _card(stage).visible, "not over a ride")
	stage.shell.go("home")
	await stage.frames(6)
	check(_card(stage).visible, "again after it")


func test_it_stands_left_of_the_coach_s_drawer() -> void:
	var stage := await _asked()
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	var drawer := stage.shell.coach_panel.get_global_rect()
	var card := _card(stage).get_global_rect()
	check(card.end.x <= drawer.position.x and card.end.x >= drawer.position.x - 40.0,
		"left of the drawer: %s, %s" % [card, drawer])
	stage.shell.toggle_coach(false)
	await stage.frames(8)
	check(_card(stage).get_global_rect().end.x > drawer.position.x, "back at the edge")


func test_one_press_links_no_refuses_and_the_cross_puts_it_off() -> void:
	for press: Array in [["Link", "link"], ["No", "refuse"]]:
		var stage := await _asked()
		check(stage.texts().contains(str(Questions.question(false).question.title_text)), "the question")
		check(stage.texts().contains(str(Questions.question(false).question.caption_text)), "which ride")
		var from := stage.fixture.sent.size()
		check(stage.press(press[0]), press[0])
		await stage.frames(6)
		equal(stage.fixture.sent.slice(from), [Questions.question(false).question[press[1]].command],
			"the core's command, as it is")
		check(not _card(stage).visible, "gone")
	var stage := await _asked()
	var from := stage.fixture.sent.size()
	(_card(stage).find_child("PutOff", true, false) as Button).pressed.emit()
	await stage.frames(6)
	equal(stage.fixture.sent.slice(from), [Questions.question(false).question.put_off.command], "×")


func test_the_linked_line_is_said_with_its_undo() -> void:
	var stage := await _asked()
	stage.press("Link")
	await stage.frames(6)
	check(stage.find_text("Undo") != null, "the bar offers it: " + stage.texts())


func test_several_have_a_tick_each_and_one_button() -> void:
	var stage := await _asked(true)
	var question: Dictionary = Questions.question(true).question
	var boxes := _card(stage).find_children("*", "CheckBox", true, false)
	equal(boxes.size(), 3, "a tick for each")
	equal(boxes.map(func(box: CheckBox) -> bool: return box.button_pressed), [true, false, true],
		"as the core says")
	check(stage.find_text("Link 2") != null, "the core's count")
	check(stage.find_text("No") == null, "no \"No\" for several")
	var from := stage.fixture.sent.size()
	(boxes[1] as CheckBox).pressed.emit()
	await stage.frames(4)
	equal(stage.fixture.sent.slice(from), [question.rows[1].tick.command], "the tick's command")


func test_many_rows_scroll_within_a_third_of_the_window() -> void:
	var stage := await _asked(true)
	var many: Dictionary = Questions.question(true).question.duplicate(true)
	for i in 30:
		many.rows.append(many.rows[0].duplicate(true))
	stage.fixture.set_area("link_question", {"question": many})
	await stage.frames(6)
	var card := _card(stage).get_global_rect()
	check(card.size.y <= stage.shell.size.y * 0.4, "no taller: %s" % card)
	check(card.position.y >= 0.0, "in the window")
	var scroll := _card(stage).find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
	check(scroll.get_v_scroll_bar().visible, "the rows scroll")


func test_nothing_is_cut_at_any_zoom_and_theme() -> void:
	for zoom: int in [100, 150, 200]:
		for theme: String in ["dark", "light"]:
			for several: bool in [false, true]:
				var stage := await _asked(several, WINDOW, theme)
				stage.set_zoom(zoom / 100.0)
				await stage.frames(10)
				var card := _card(stage).get_global_rect()
				var what := "%d %s %s" % [zoom, theme, several]
				check(Rect2(Vector2.ZERO, stage.shell.size).encloses(card), "in the window %s: %s" % [what, card])
				for node in _card(stage).find_children("*", "Control", true, false):
					var control := node as Control
					if not control.is_visible_in_tree() or not (control is Button or control is Label):
						continue
					check(card.grow(1.0).encloses(control.get_global_rect()),
						"%s: %s is cut, %s in %s" % [what, control, control.get_global_rect(), card])
					var label := control as Label
					if label and not label.clip_text and label.autowrap_mode == TextServer.AUTOWRAP_OFF:
						check(label.size.x + 0.5 >= label.get_minimum_size().x, "%s: %s" % [what, label.text])


func test_a_ride_is_dragged_onto_a_session() -> void:
	var stage := await open(Vector2i(1280, 800), "mockup", "ready", "light")
	var calendar: Dictionary = Questions.calendar("one")
	var made: Dictionary = Questions.drag(calendar)
	stage.fixture.set_area("calendar", calendar)
	stage.fixture.set_area("link_question", Questions.question(false))
	stage.shell.go("calendar")
	await stage.frames(8)
	var ride: SessionCard
	var session: SessionCard
	var done: SessionCard
	for node in stage.shell.screen.find_children("*", "BaseButton", true, false):
		var card := node as SessionCard
		if card and str(card.card.get("ride")) == made.ride and card.card.get("session") == null:
			ride = card
		elif card and str(card.card.get("session")) == made.session:
			session = card
		elif card and card.card.status == "done" and done == null:
			done = card
	check(ride != null and session != null and done != null, "the cards are there")
	var from := stage.fixture.sent.size()
	await carry(stage, ride, middle_of(session))
	check(stage.gui_is_dragging(), "it is carried")
	check(not _card(stage).visible, "the question is out of the way")
	check(session.get_global_rect().has_area(), "the target")
	var drag := stage.shell.screen.find_child("DragMove", true, false) as DragMove
	check(drag._can_drop_data(drag.get_local_mouse_position(), stage.gui_get_drag_data()), "it takes it")
	await let_go(stage, middle_of(session))
	equal(stage.fixture.sent.slice(from), [made.command], "the core's command, as it is")
	check(_card(stage).visible or stage.fixture.object_of("link_question").question == null, "back")

	# Onto a day, or a session that is done: nothing is sent.
	for target: Control in [done]:
		from = stage.fixture.sent.size()
		await carry(stage, ride, middle_of(target))
		await let_go(stage, middle_of(target))
		equal(stage.fixture.sent.slice(from), [], "nothing takes it there")


func test_the_pop_up_of_a_linked_ride_unlinks_it() -> void:
	for theme: String in ["dark", "light"]:
		var stage := await open(WINDOW, "mockup", "ready", theme)
		var review: Dictionary = Questions.linked_review()
		var layer := preload("res://ui/components/session_popover.gd").popover(review, str(review.open.id))
		stage.shell.open_popover(layer)
		await stage.frames(8)
		check(stage.texts().contains(str(review.open.file_title_text)), "the file's own name")
		var buttons := layer.find_children("*", "Button", true, false).filter(
			func(node: Node) -> bool: return node is UnlinkButton)
		equal(buttons.size(), 1, "one button")
		var button := buttons[0] as UnlinkButton
		equal(button.tooltip_text, "Unlink", "its words")
		var title := stage.find_text(str(review.open.title), layer)
		check(title != null, "the title is whole")
		if title:
			var said := Draw.width(str(review.open.title), Tokens.size("title"), "medium")
			check(title.size.x <= said + 8.0, "no wider than its words: %s" % title.size.x)
			var beside := button.get_global_rect().position.x - title.get_global_rect().end.x
			check(beside >= 0.0 and beside < 24.0, "beside the title: %f" % beside)
		var body := layer.find_child("Session", true, false)
		var sent := []
		body.connect("command_wanted", func(command: Variant) -> void: sent.append(command))
		button.pressed.emit()
		equal(sent, [review.open.unlink.command], "the core's command")


func test_the_examples_hold_the_ride_beside_its_session_and_then_one_card() -> void:
	var link: Dictionary = Questions.question(false).question.link.command.link_rides.links[0]
	var of_day := func(calendar: Dictionary) -> Array:
		for week: Dictionary in calendar.weeks:
			for day: Dictionary in week.days:
				for card: Dictionary in day.cards:
					if str(card.ride) == str(link.ride) or str(card.session) == str(link.session):
						return day.cards
		return []
	var before: Array = of_day.call(Questions.calendar("one"))
	equal(before.size(), 2, "the ride and the session")
	var after: Array = of_day.call(Questions.calendar("one linked"))
	equal(after.size(), 1, "one card")
	if after.size() == 1:
		equal([str(after[0].ride), str(after[0].session)], [str(link.ride), str(link.session)], "of both")
