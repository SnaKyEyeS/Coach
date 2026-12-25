extends TestCase
## The card of a race on the page of the saved ride and in the calendar's pop-up,
## on the recorded one (`recorded/race_saved.jsonl`).

const SummaryPage := preload("res://ui/screens/ride/summary_page.gd")
const SessionPopover := preload("res://ui/screens/home/session_popover.gd")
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
	var list := []
	for column in card.find_child("Standings", true, false).get_children():
		for row in column.get_children():
			list.append([(row.get_child(0) as Label).text, (row.get_child(2) as Label).text,
				(row.get_child(3) as Label).text, row.get_meta("me")])
	return list


func _ride() -> Dictionary:
	return _replay.state("ride_review").ride_review.ride


func _words(line: Dictionary) -> String:
	if line.time == null:
		return line.unfinished_text
	return line.time.text if line.gap_text == null else line.gap_text


func test_the_card_says_the_core_s_words_and_marks_his_own_line() -> void:
	await _saved()
	var card := _card()
	check(card != null, "a card")
	var review: Dictionary = _ride().race
	var texts := card.find_children("*", "Label", true, false).map(func(l: Label) -> String: return l.text)
	equal(texts.slice(0, 2), [review.about_text, review.setup_text], "the two sentences")
	equal(_lines(card), review.race.result.map(func(line: Dictionary) -> Array:
		return [str(int(line.rank)), line.name, _words(line), line.is_me]), "everybody in order")
	var columns := card.find_child("Standings", true, false)
	equal([columns.get_child(0).get_child_count(), columns.get_child(1).get_child_count()], [6, 6],
		"in two columns")
	var page := _stage.shell.screen.find_child("Summary", true, false) as SummaryPage
	check(card.get_global_rect().end.y < page.get_global_rect().end.y, "within the window")


func test_ended_early_those_who_were_home_keep_their_times() -> void:
	await _saved(func(replay: ReplayCore) -> void: RaceStates.ended_early(replay, 4))
	var lines := _lines(_card())
	var said := lines.map(func(l: Array) -> bool: return l[2] == "Not finished")
	equal(said, [false, false, false, false, true, true, true, true, true, true, true, true], "four were home")
	equal(lines.filter(func(l: Array) -> bool: return l[3]).map(func(l: Array) -> String: return l[2]),
		["Not finished"], "he was not")


func test_twenty_riders_leave_the_figures_on_the_screen() -> void:
	await _saved(func(replay: ReplayCore) -> void: RaceStates.saved_riders(replay, 20))
	equal(_lines(_card()).size(), 21, "everybody")
	var page := _stage.shell.screen.find_child("Summary", true, false) as SummaryPage
	var figures := _card().get_parent().get_child(_card().get_index() + 1) as Control
	check(figures.get_global_rect().end.y <= page.get_global_rect().end.y,
		"the figures are seen without scrolling: %s in %s" % [figures.get_global_rect(), page.get_global_rect()])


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
