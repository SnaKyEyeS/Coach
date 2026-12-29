extends TestCase
## The card of a race on the page of the saved ride and in the calendar's pop-up,
## on the recorded one (`recorded/race_saved.jsonl`).

const SummaryPage := preload("res://ui/screens/ride/summary_page.gd")
const SessionPopover := preload("res://ui/components/session_popover.gd")
const HomeScreen := preload("res://ui/screens/home/home_screen.gd")
const Jersey := preload("res://ui/components/jersey.gd")

var _replay: ReplayCore


func _saved(change := Callable(), window := Vector2i(1440, 900)) -> void:
	close()
	_replay = ReplayCore.new("race_saved")
	if change.is_valid():
		change.call(_replay)
	_stage = Stage.new(window, "mockup", "ready", "dark", _replay)
	add_child(_stage)
	await _stage.frames(8)


func _card() -> Control:
	return _stage.shell.find_child("RaceCard", true, false) as Control


## Each line of the card as [rank, name, what is said of him, whether it is his].
func _lines(card: Control) -> Array:
	return card.find_child("Standings", true, false).get_children().map(func(row: Control) -> Array:
		return [(row.get_child(0) as Label).text, (row.get_child(2) as Label).text,
			(row.get_child(3) as Label).text, row.get_meta("me")])


## The left edges of the card's columns and the tops of the rows of each.
func _columns(card: Control) -> Dictionary:
	var columns := {}
	for row: Control in card.find_child("Standings", true, false).get_children():
		var left := roundi(row.position.x)
		columns[left] = columns.get(left, []) + [[roundi(row.position.y), roundi(row.size.y)]]
	return columns


func _ride() -> Dictionary:
	return _replay.state("ride_review").ride_review.ride


func test_the_card_says_the_core_s_words_and_marks_his_own_line() -> void:
	await _saved()
	var card := _card()
	check(card != null, "a card")
	var review: Dictionary = _ride().race
	var texts := card.find_children("*", "Label", true, false).map(func(l: Label) -> String: return l.text)
	equal(texts.slice(0, 2), [review.placing_text, review.setup_text], "the two sentences")
	check(not texts.any(func(said: String) -> bool: return said.begins_with("Race")),
		"the page says Race: the card does not say it again")
	equal(_lines(card), review.race.result.map(func(line: Dictionary) -> Array:
		return [line.rank_number_text, line.name, line.result_text, line.is_me]), "everybody in order")
	var page := _stage.shell.screen.find_child("Summary", true, false) as SummaryPage
	check(card.get_global_rect().end.y < page.get_global_rect().end.y, "within the window")


func test_ended_early_those_who_were_home_keep_their_times() -> void:
	await _saved(func(replay: ReplayCore) -> void: RaceStates.ended_early(replay, 4))
	var lines := _lines(_card())
	var said := lines.map(func(l: Array) -> bool: return l[2] == "Not finished")
	equal(said, [false, false, false, false, true, true, true, true, true, true, true, true], "four were home")
	equal(lines.filter(func(l: Array) -> bool: return l[3]).map(func(l: Array) -> String: return l[2]),
		["Not finished"], "he was not")


## The columns take the card's width and their rows stand in line, the rider's
## own too.
func test_the_columns_fill_the_card_and_their_rows_are_in_line() -> void:
	await _saved()
	var card := _card()
	var columns := _columns(card)
	equal(columns.size(), 3, "three across at 1440: %s" % [columns.keys()])
	var rows: Array = columns.values()
	equal(rows.map(func(c: Array) -> int: return c.size()), [4, 4, 4], "of one length")
	check(rows[1] == rows[0] and rows[2] == rows[0], "row for row: %s" % [rows])
	var standings := card.find_child("Standings", true, false) as Control
	var last: Control = standings.get_child(standings.get_child_count() - 1)
	check(absf(last.get_global_rect().end.x - standings.get_global_rect().end.x) < 2.0, "to the card's edge")


func test_twenty_riders_leave_the_figures_on_the_screen() -> void:
	await _saved(func(replay: ReplayCore) -> void: RaceStates.saved_riders(replay, 20))
	equal(_lines(_card()).size(), 21, "everybody")
	var page := _stage.shell.screen.find_child("Summary", true, false) as SummaryPage
	var figures := _card().get_parent().get_child(_card().get_index() + 1) as Control
	check(figures.get_global_rect().end.y <= page.get_global_rect().end.y,
		"the figures are seen without scrolling: %s in %s" % [figures.get_global_rect(), page.get_global_rect()])
	check(_card().size.y <= 260.0, "the card is compact: %s" % _card().size)


## The pop-up of the saved race as the calendar opens it.
func _pop_up(window: Vector2i, bots := 11) -> Popover:
	await _saved(func(replay: ReplayCore) -> void: RaceStates.saved_riders(replay, bots), window)
	_stage.shell.go("home")
	await _stage.frames(6)
	(_stage.shell.screen as HomeScreen).open_ride(str(_replay.state("review").review.open.id))
	await _stage.frames(10)
	return _stage.shell.popover


func test_twenty_one_riders_need_no_scrolling() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(1280, 720)]:
		await _saved(func(replay: ReplayCore) -> void: RaceStates.saved_riders(replay, 20), window)
		var page := _stage.shell.screen.find_child("Summary", true, false) as SummaryPage
		# The riders and the ride are seen at once; the coach's card, with the room
		# it keeps, may push what follows it further down. "Done" stays in sight.
		var sides := page.find_child("Ways", true, false).get_parent() as Control
		var shown := Rect2(sides.global_position, Vector2(sides.size.x, sides.get_combined_minimum_size().y))
		check(shown.position.y >= page.global_position.y and shown.end.y <= page.get_global_rect().end.y + 0.5,
			"%s: the ride's side is whole: %s in %s" % [window, shown, page.get_global_rect()])
		check(page.get_global_rect().encloses(_stage.find_text("Done").get_global_rect()), "%s: Done" % window)
		var layer := await _pop_up(window, 20)
		var scroll := layer.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
		# The riders and the ride; the coach's look at it may be further down.
		var card := layer.find_child("CoachLook", true, false) as Control
		var content := scroll.get_child(0) as Control
		var below := card.size.y + 20.0 if card else 0.0
		check(content.size.y - below <= scroll.size.y + 0.5, "%s: the pop-up is whole: %s in %s"
			% [window, content.size, scroll.size])
		equal(_lines(layer.find_child("RaceCard", true, false)).size(), 21, "everybody")


func test_the_rider_s_dot_is_that_of_the_world_he_rode_in() -> void:
	for world: String in ["", "white_rim"]:
		await _saved(func(replay: ReplayCore) -> void: RaceStates.ridden_in(replay, world))
		var mine := _card().find_child("Standings", true, false).get_children().filter(
			func(row: Control) -> bool: return row.get_meta("me"))
		var dot := (mine[0] as Control).get_child(1) as Jersey.Dot
		equal(dot.jersey.main, Tokens.jersey(0, world), "on the page: '%s'" % world)
		var body := SessionPopover.content(_replay.state("review").review, str(_ride().id))
		add_child(body)
		var there := body.find_child("Standings", true, false).get_children().filter(
			func(row: Control) -> bool: return row.get_meta("me"))
		equal(((there[0] as Control).get_child(1) as Jersey.Dot).jersey.main, Tokens.jersey(0, world),
			"in the pop-up: '%s'" % world)
		body.queue_free()


func test_the_calendar_s_pop_up_has_the_card_too() -> void:
	await _saved()
	var open: Dictionary = _replay.state("review").review.open
	var body := SessionPopover.content({"open": open}, str(open.id))
	add_child(body)
	check(body.find_child("RaceCard", true, false) != null, "the card")
	body.queue_free()
	var plain := open.duplicate()
	plain.race = null
	var other := SessionPopover.content({"open": plain}, str(open.id))
	check(other.find_child("RaceCard", true, false) == null, "none for another ride")
	other.free()
