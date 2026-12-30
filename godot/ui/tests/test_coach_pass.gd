extends TestCase
## The coach's drawer: a proposal's reason and the answer to it in words, and the
## earlier conversations and the notes beside the one shown.

const PROPOSAL := "01a29e96-9b40-7000-8000-00000000f002"
const REASON := "Monday's 3 × 10 went well and your heart rate stayed steady, so Saturday can go to 3 × 12."
const WHY := "Not Saturday, I'm away"


func _of(stage: Stage, key: String, under: Node = null) -> Control:
	var root: Node = under if under else stage.shell.coach_panel
	for node: Control in root.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


func _press(stage: Stage, key: String) -> void:
	var button := _of(stage, key) as BaseButton
	check(button != null and not button.disabled, "there to press: " + key)
	if button:
		button.pressed.emit()
	await stage.frames(6)


func _card(stage: Stage, id := PROPOSAL) -> ProposalPanel:
	var apply := _of(stage, "accept " + id)
	if not apply:
		apply = _of(stage, "answer field " + id)
	var node: Node = apply
	while node and not node is ProposalPanel:
		node = node.get_parent()
	return node as ProposalPanel


## The drawer open with a proposal of the coach's that waits, `reason` as it says.
func _proposal(window := Vector2i(1280, 800), reason := REASON, theme := "light") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	for one: Dictionary in proposals.pending:
		if str(one.id) == PROPOSAL:
			one.reason = reason
			one.evidence = []
	stage.fixture.set_area("proposals", proposals)
	stage.fixture.chat().delay = 0.0
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	return stage


func _sent(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has(name_of))


## Where everything of the card above its foot is.
func _above(card: ProposalPanel) -> Array:
	var box := card.get_child(0)
	var all: Array = [card.get_global_rect().position]
	for i in box.get_child_count() - 1:
		all.append((box.get_child(i) as Control).get_global_rect())
	return all


func test_a_proposal_says_why_before_what() -> void:
	var stage := await _proposal()
	var card := _card(stage)
	var first := card.get_child(0).get_child(0) as Label
	equal(first.text, REASON, "the reason first")
	check(not "PROPOSED CHANGES" in stage.texts(), "no heading over it")
	var apply := _of(stage, "accept " + PROPOSAL) as Button
	var decline := _of(stage, "decline " + PROPOSAL) as Button
	var answer := _of(stage, "answer " + PROPOSAL) as Button
	equal([apply.text, decline.text, answer.text], ["Apply", "Decline", "Answer…"], "three, in order")
	check(apply.global_position.x < decline.global_position.x
		and decline.global_position.x < answer.global_position.x, "in a row")
	equal([apply.size.y, decline.size.y, answer.size.y], [32.0, 32.0, 32.0], "slim")


func test_one_without_a_reason_keeps_its_heading() -> void:
	var stage := await _proposal(Vector2i(1280, 800), "")
	check("PROPOSED CHANGES" in stage.texts(), "the heading")
	check(_of(stage, "answer " + PROPOSAL) != null, "and it can be answered")


func test_answer_takes_the_buttons_place_and_nothing_above_moves() -> void:
	for window: Vector2i in [Vector2i(1280, 800), Vector2i(1280, 560), Vector2i(1000, 700)]:
		var stage := await _proposal(window)
		var card := _card(stage)
		var before := _above(card)
		var bottom := card.get_global_rect().end.y
		await _press(stage, "answer " + PROPOSAL)
		card = _card(stage)
		equal(_above(card), before, "%s: opened, nothing above moved" % window)
		var field := _of(stage, "answer field " + PROPOSAL) as GrowingField
		check(field.has_focus(), "%s: the field has the keyboard" % window)
		check(_of(stage, "accept " + PROPOSAL) == null, "%s: in the buttons' place" % window)
		var caption := stage.find_text("Declines this and tells your coach why.") as Label
		var scroll := stage.shell.coach_panel.find_children("*", "ScrollContainer", true, false)[0] as ScrollContainer
		check(caption.get_global_rect().end.y <= scroll.get_global_rect().end.y + 0.5,
			"%s: the caption is seen" % window)
		await _press(stage, "answer back " + PROPOSAL)
		card = _card(stage)
		equal(_above(card), before, "%s: closed, nothing above moved" % window)
		equal(card.get_global_rect().end.y, bottom, "%s: as tall as before" % window)
		check(_of(stage, "answer " + PROPOSAL).has_focus(), "%s: the keyboard on Answer" % window)


func test_escape_leaves_the_answer_first_and_then_the_drawer() -> void:
	var stage := await _proposal()
	await _press(stage, "answer " + PROPOSAL)
	stage.key(KEY_C)
	await stage.frames(3)
	check(stage.shell.coach_open, "C is a letter there")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.coach_open, "the drawer stays")
	check(_of(stage, "answer field " + PROPOSAL) == null and _of(stage, "accept " + PROPOSAL) != null,
		"the buttons are back")
	check(_of(stage, "answer " + PROPOSAL).has_focus(), "the keyboard on Answer")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(not stage.shell.coach_open, "the next closes it")


func test_an_empty_answer_does_nothing_and_what_is_typed_stays() -> void:
	var stage := await _proposal()
	await _press(stage, "answer " + PROPOSAL)
	var field := _of(stage, "answer field " + PROPOSAL) as GrowingField
	field.text = "   "
	field.submitted.emit()
	await _press(stage, "answer send " + PROPOSAL)
	equal(_sent(stage, "decline"), [], "nothing sent")
	field = _of(stage, "answer field " + PROPOSAL) as GrowingField
	field.text = "Later"
	stage.shell.toggle_coach(false)
	await stage.frames(3)
	stage.shell.toggle_coach(true)
	await stage.frames(6)
	stage.shell.chat.changed.emit()
	await stage.frames(3)
	equal((_of(stage, "answer field " + PROPOSAL) as GrowingField).text, "Later", "kept")
	equal((_of(stage, "answer field " + PROPOSAL) as GrowingField).longest, ProposalPanel.LONGEST_ANSWER, "capped")


func test_enter_or_the_arrow_declines_with_the_words_and_leaves_one_line() -> void:
	for by_arrow: bool in [false, true]:
		var stage := await _proposal()
		await _press(stage, "answer " + PROPOSAL)
		var field := _of(stage, "answer field " + PROPOSAL) as GrowingField
		field.text = "  " + WHY + " "
		if by_arrow:
			await _press(stage, "answer send " + PROPOSAL)
		else:
			field.submitted.emit()
			await stage.frames(6)
		equal(stage.fixture.chat().commands.filter(
			func(c: Variant) -> bool: return c is Dictionary and c.has("answer")).map(
			func(c: Dictionary) -> Array: return [c.answer.proposal, c.answer.words]),
			[[PROPOSAL, WHY]], "answered with why")
		var line := stage.find_text("Declined · " + WHY) as Label
		check(line != null, "one line stays")
		if line:
			var card := line.get_parent().get_parent() as ProposalPanel
			equal(card.get_child(0).get_child_count(), 1, "and nothing else of the card")
			check(line.size.y < 24.0 and line.clip_text, "one line, cut if long")
		check(not REASON in stage.texts(), "the reason is gone")


func test_a_plain_decline_stays_as_it_was() -> void:
	var stage := await _proposal()
	await _press(stage, "decline " + PROPOSAL)
	equal(_sent(stage, "decline"), [{"decline": {"id": PROPOSAL, "note": ""}}], "no words")


func test_the_answer_goes_on_after_it_and_a_new_proposal_comes_below() -> void:
	var stage := await _proposal()
	var coach := stage.fixture.chat()
	coach.script_name = "waiting"
	var proposals: Dictionary = stage.fixture.object_of("proposals").duplicate(true)
	var waiting: Array = proposals.pending
	proposals.pending = []
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(3)
	stage.shell.chat.ask("Can the sweet spot be longer this week?")
	await stage.frames(6)
	proposals = proposals.duplicate(true)
	proposals.pending = waiting.filter(func(p: Dictionary) -> bool: return str(p.id) == PROPOSAL)
	stage.fixture.set_area("proposals", proposals)
	await stage.frames(6)
	await _press(stage, "answer " + PROPOSAL)
	var field := _of(stage, "answer field " + PROPOSAL) as GrowingField
	field.text = WHY
	field.submitted.emit()
	await stage.frames(4)
	coach._say({"text": {"conversation": coach.ID, "text": "Then Sunday."}})
	await stage.frames(6)
	var line := stage.find_text("Declined · " + WHY)
	var more: Control = null
	for node: RichTextLabel in stage.shell.coach_panel.find_children("*", "RichTextLabel", true, false):
		if node.get_parsed_text() == "Then Sunday.":
			more = node
	check(line != null and more != null and line.global_position.y < more.global_position.y,
		"what the coach says next comes under the declined one")


func _conversation(id: String, title: String, group: String, day: String) -> Dictionary:
	return {"id": id, "title": title, "started_at_unix_ms": 1797000000000, "started_unix_ms": 1797000000000,
		"started_text": day + ", 18:41", "group_text": group, "day_text": day,
		"delete_confirm_text": "Delete this conversation?", "backend_session": null}


## The drawer open with three conversations to be listed.
func _listed(window := Vector2i(1280, 800), theme := "light") -> Stage:
	var stage := await open(window, "mockup", "ready", theme)
	var coach := stage.fixture.chat()
	coach.delay = 0.0
	coach.conversations.append_array([
		_conversation("c2", "My left knee is sore after the long ride, what now, and what should I change?",
			"Earlier", "Sat 12 Dec"),
		_conversation("c3", "Is my FTP still right?", "Earlier", "Sun 29 Nov 2025")])
	coach.messages["c3"] = [coach._message("rider", "Is my FTP still right?")]
	stage.shell.go("calendar")
	await stage.frames(4)
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	return stage


func _switch(stage: Stage, to: String) -> void:
	await _press(stage, "title " + to)


func test_the_head_names_three_pages_and_keeps_its_height() -> void:
	var stage := await _listed()
	var head := _of(stage, "title talk").get_parent().get_parent().get_parent().get_parent() as Control
	var high := head.size.y
	equal(high, 52.0, "as high as before")
	for view: String in ["earlier", "notes", "talk"]:
		await _switch(stage, view)
		equal(stage.shell.coach_panel.view, view, view)
		equal(head.size.y, high, view + ": the same height")
		equal(_of(stage, "title " + view).theme_type_variation, &"PageTitleCurrent", view + ": marked")
		check(_of(stage, "Close the coach panel") != null, view + ": the cross")
		equal(_of(stage, "coach message") != null, view == "talk", view + ": the field")
	check(_of(stage, "New") != null, "New at the right")


func test_the_page_stays_while_closed_and_the_ways_of_asking_show_the_talk() -> void:
	var stage := await _listed()
	var bar := func() -> Button:
		return _of(stage, "coach", stage.shell) as Button
	await _switch(stage, "notes")
	bar.call().pressed.emit()
	await stage.frames(4)
	bar.call().pressed.emit()
	await stage.frames(5)
	equal(stage.shell.coach_panel.view, "notes", "by the top bar, as left")
	stage.shell.toggle_coach(false)
	stage.key(KEY_C)
	await stage.frames(5)
	equal(stage.shell.coach_panel.view, "talk", "by C, the conversation")
	await _switch(stage, "earlier")
	stage.shell.ask_coach()
	await stage.frames(5)
	equal(stage.shell.coach_panel.view, "talk", "by a button that asks")
	check(_of(stage, "coach message").has_focus(), "with the keyboard")


func test_earlier_lists_the_conversations_under_their_headings() -> void:
	var stage := await _listed()
	await _switch(stage, "earlier")
	var texts := stage.texts()
	for wanted in ["THIS WEEK", "EARLIER", "Tue 22 Dec", "Is my FTP still right?", "Sun 29 Nov 2025",
			"New conversation"]:
		check(texts.contains(wanted), wanted)
	var long := _of(stage, "conversation c2") as Button
	equal(long.text_overrun_behavior, TextServer.OVERRUN_TRIM_ELLIPSIS, "cut with an ellipsis")
	var pane := stage.shell.coach_panel.get_global_rect()
	for node: Control in stage.shell.coach_panel.find_children("*", "Label", true, false):
		if node.is_visible_in_tree():
			check(node.get_global_rect().end.x <= pane.end.x + 0.5, "inside: " + (node as Label).text)
	var row := long.get_parent() as CoachEarlier.Row
	check(not row.is_active() and row.bin.modulate.a == 0.0, "no bin at rest")
	long.grab_focus()
	await stage.frames(3)
	check(row.is_active() and row.bin.modulate.a == 1.0, "the bin with the keyboard")
	stage.key(KEY_TAB)
	await stage.frames(3)
	check(row.bin.has_focus() and row.is_active(), "Tab goes to it")


func test_a_row_opens_its_conversation_and_it_is_marked() -> void:
	var stage := await _listed()
	await _switch(stage, "earlier")
	await _press(stage, "conversation c3")
	equal(stage.shell.coach_panel.view, "talk", "back to the conversation")
	check("Is my FTP still right?" in stage.texts(), "its messages")
	check(_of(stage, "coach message").has_focus(), "ready to write")
	equal(stage.shell.chat.shown_conversation(), "c3", "that one")


func test_a_row_has_a_bin_and_no_menu() -> void:
	var stage := await _listed()
	await _switch(stage, "earlier")
	var bin := _of(stage, "delete c3") as BinButton
	check(bin != null and bin.text.is_empty() and bin.tooltip_text == "Delete", "a bin, named")
	check(_of(stage, "more c3") == null, "no menu's button")
	# As on the list that had "…": the row, the title and the button's place.
	var row := bin.get_parent() as CoachEarlier.Row
	var title := _of(stage, "conversation c3")
	equal(row.size, Vector2(359, 34), "the row")
	equal(Rect2(title.position, title.size), Rect2(0, 0, 237, 34), "the title")
	equal(Rect2(bin.position, bin.size), Rect2(321, 4, 36, 27), "where the dots were")


func test_the_bin_is_quiet_until_it_is_pointed_at_or_has_the_keyboard() -> void:
	for theme: String in ["light", "dark"]:
		var stage := await _listed(Vector2i(1280, 800), theme)
		await _switch(stage, "earlier")
		var bin := _of(stage, "delete c3") as BinButton
		equal(bin.ink(), Tokens.c("muted"), theme + ": quiet at rest")
		bin.grab_focus()
		await stage.frames(3)
		equal(bin.ink(), Tokens.c("bad_text"), theme + ": with the keyboard")
		bin.release_focus()
		stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
		pointer(stage, middle_of(bin))
		await stage.frames(3)
		equal(bin.ink(), Tokens.c("bad_text"), theme + ": under the pointer")


func test_one_press_asks_and_the_yes_deletes() -> void:
	var stage := await _listed()
	await _switch(stage, "earlier")
	var coach := stage.fixture.chat()
	await _press(stage, "delete c3")
	check("Delete this conversation?" in stage.texts() and stage.find_text("Cancel") != null, "asked at once")
	equal(_deletions(coach), [], "nothing yet")
	check(stage.press("Delete"), "Delete")
	await stage.frames(8)
	check(stage.shell.popover == null, "the question is gone")
	equal(_deletions(coach), [{"delete": {"conversation": "c3"}}], "deleted, and once")
	check(_of(stage, "conversation c3") == null, "gone from the list")
	check(stage.shell.coach_open and stage.shell.coach_panel.view == "earlier", "the list stays")
	check(stage.gui_get_focus_owner() != null
		and stage.shell.coach_panel.is_ancestor_of(stage.gui_get_focus_owner()), "with the keyboard")


func test_cancel_and_escape_delete_nothing() -> void:
	var stage := await _listed()
	await _switch(stage, "earlier")
	var coach := stage.fixture.chat()
	(_of(stage, "delete c3") as Button).grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(5)
	check("Delete this conversation?" in stage.texts(), "Enter on the bin asks")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.popover == null and stage.shell.coach_open, "the question first")
	check(_of(stage, "delete c3").has_focus(), "the bin has the keyboard again")
	await _press(stage, "delete c3")
	check(stage.press("Cancel"), "Cancel")
	await stage.frames(5)
	check(stage.shell.popover == null, "no menu behind the question")
	equal(_deletions(coach), [], "nothing was sent")
	check(_of(stage, "conversation c3") != null, "still listed")
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(not stage.shell.coach_open, "then the drawer")


func test_the_bin_of_the_conversation_being_answered_is_refused() -> void:
	var stage := await _listed()
	stage.fixture.chat().script_name = "quiet"
	stage.shell.chat.ask("And Sunday?")
	await stage.frames(6)
	await _switch(stage, "earlier")
	var answering := stage.shell.chat.answering_conversation()
	var bin := _of(stage, "delete " + answering) as Button
	check(bin != null and bin.disabled, "no deleting it yet")
	equal(bin.tooltip_text, "The coach is still answering in it.", "and why")
	check(not (_of(stage, "delete c3") as Button).disabled, "the others can go")


func _deletions(coach: Variant) -> Array:
	return coach.commands.filter(func(c: Variant) -> bool: return c is Dictionary and c.has("delete"))


func test_no_conversations_say_so_and_new_begins_one() -> void:
	var stage := await _listed()
	stage.fixture.chat().conversations = []
	await _switch(stage, "earlier")
	check("No earlier conversations." in stage.texts(), "empty")
	check(stage.press("New conversation"), "the button")
	await stage.frames(8)
	equal(stage.shell.coach_panel.view, "talk", "the conversation")
	check("new" in stage.fixture.chat().commands, "a new one")


func test_another_conversation_can_be_read_while_the_coach_answers() -> void:
	var stage := await _listed()
	var coach := stage.fixture.chat()
	coach.script_name = "quiet"
	stage.shell.chat.ask("How was my week?")
	await stage.frames(4)
	coach.is_answering = true
	await _switch(stage, "earlier")
	check((stage.find_text("New conversation") as Button).disabled, "no new one meanwhile")
	await _press(stage, "conversation c3")
	check(stage.shell.chat.is_busy and stage.shell.chat.answers_elsewhere(), "it still answers")
	check(CoachChat.ELSEWHERE in stage.texts(), "and says where")
	check("Is my FTP still right?" in stage.texts(), "this one is read")
	check(not coach.commands.has("cancel"), "nothing was stopped")
	coach._say({"text": {"conversation": coach.ID, "text": "Elsewhere."}})
	await stage.frames(3)
	check(not "Elsewhere." in stage.texts(), "its words are not here")
	coach.is_answering = true
	await _switch(stage, "earlier")
	await _press(stage, "conversation " + coach.ID)
	check(stage.shell.chat.is_busy and not stage.shell.chat.answers_elsewhere(), "back in it, still answering")
	await _switch(stage, "earlier")
	await _press(stage, "conversation c3")
	coach._say({"turn_ended": {"conversation": coach.ID, "outcome": "answered", "usage": null}})
	await stage.frames(4)
	check(not stage.shell.chat.is_busy, "over")
	check(not CoachChat.ELSEWHERE in stage.texts(), "and no longer said")


func test_the_notes_are_listed_and_unfold() -> void:
	var stage := await _listed()
	var notes: Dictionary = stage.fixture.object_of("coach_notes").duplicate(true)
	notes.notes[0].text = "First paragraph.\n\nThe second one."
	stage.fixture.set_area("coach_notes", notes)
	await _switch(stage, "notes")
	var texts := stage.texts()
	for wanted in ["What your coach keeps in mind. Yours to change.", "MON 21 DEC", "First paragraph.", "TUE 1 DEC"]:
		check(texts.contains(wanted), wanted)
	check(not "The second one." in texts, "folded")
	var id: String = notes.notes[0].id
	await _press(stage, "fold " + id)
	check("The second one." in stage.texts(), "unfolded")
	await _press(stage, "fold " + id)
	check(not "The second one." in stage.texts(), "folded again")


func test_a_note_is_changed_in_place() -> void:
	var stage := await _listed()
	await _switch(stage, "notes")
	var id: String = stage.fixture.object_of("coach_notes").notes[1].id
	await _press(stage, "note " + id)
	check(stage.press("Edit"), "Edit")
	await stage.frames(8)
	var field := _of(stage, "note field " + id) as TextEdit
	check(field != null and field.has_focus(), "a field in its place, with the keyboard")
	field.text = "No test on a Thursday."
	field.text_changed.emit()
	stage.key(KEY_ESCAPE)
	await stage.frames(5)
	check(stage.shell.coach_open and _of(stage, "note save " + id).has_focus(), "Escape leaves the field")
	equal((_of(stage, "note field " + id) as TextEdit).text, "No test on a Thursday.", "what was typed stays")
	await _press(stage, "note save " + id)
	equal(_sent(stage, "edit_log_entry"),
		[{"edit_log_entry": {"id": id, "text": "No test on a Thursday."}}], "saved")
	check(_of(stage, "note field " + id) == null and "No test on a Thursday." in stage.texts(), "shown")
	await _press(stage, "note " + id)
	stage.press("Edit")
	await stage.frames(8)
	field = _of(stage, "note field " + id) as TextEdit
	field.text = "  "
	field.text_changed.emit()
	check((_of(stage, "note save " + id) as Button).disabled, "an empty note is not saved")
	await _press(stage, "note cancel " + id)
	equal(_sent(stage, "edit_log_entry").size(), 1, "Cancel sends nothing")
	check("No test on a Thursday." in stage.texts(), "as it was")


func test_deleting_a_note_asks_once() -> void:
	var stage := await _listed()
	await _switch(stage, "notes")
	var id: String = stage.fixture.object_of("coach_notes").notes[0].id
	await _press(stage, "note " + id)
	stage.press("Delete")
	await stage.frames(4)
	check("Delete this note? Your coach will forget it." in stage.texts(), "asked in the core's words")
	equal(_sent(stage, "delete_log_entry"), [], "nothing yet")
	stage.press("Delete")
	await stage.frames(8)
	equal(_sent(stage, "delete_log_entry"), [{"delete_log_entry": {"id": id}}], "deleted")
	check(not "MON 21 DEC" in stage.texts(), "gone")


func test_no_notes_are_one_quiet_sentence() -> void:
	var stage := await _listed()
	stage.fixture.set_area("coach_notes", {"notes": [], "older": 0, "older_text": null})
	await _switch(stage, "notes")
	check("Nothing yet. Your coach notes what you decide together." in stage.texts(), "empty")
	check(not "Yours to change." in stage.texts(), "only that")


func test_at_each_size_the_three_pages_fit() -> void:
	for window: Vector2i in [Vector2i(1000, 700), Vector2i(1280, 720)]:
		for zoom in [100, 150]:
			for theme: String in ["light", "dark"]:
				var stage := await _listed(window, theme)
				stage.fixture.set_setting("interface.zoom", zoom)
				var notes: Dictionary = stage.fixture.object_of("coach_notes").duplicate(true)
				notes.notes[0].text = "A long note. ".repeat(60)
				stage.fixture.set_area("coach_notes", notes)
				await stage.frames(6)
				for view: String in ["talk", "earlier", "notes"]:
					await _switch(stage, view)
					var how := "%s %d %% %s, %s" % [window, zoom, theme, view]
					var pane := stage.shell.coach_panel.get_global_rect()
					check(pane.position.x >= 0.0 and pane.end.x <= stage.shell.size.x + 0.5, how + ": in the window")
					for node: Control in stage.shell.coach_panel.find_children("*", "Control", true, false):
						if not node.is_visible_in_tree() or not (node is Label or node is Button):
							continue
						var rect := node.get_global_rect()
						check(rect.position.x >= pane.position.x - 0.5 and rect.end.x <= pane.end.x + 0.5,
							"%s: %s is not cut: %s" % [how, node.get("text"), rect])
				close()


func test_fifty_switches_leave_nothing_behind() -> void:
	var stage := await _listed()
	for view: String in ["earlier", "notes", "talk"]:
		await _switch(stage, view)
	await stage.frames(10)
	var panel := stage.shell.coach_panel
	var nodes := panel.find_children("*", "", true, false).size()
	var connected := stage.core.changed.get_connections().size() + stage.shell.chat.changed.get_connections().size()
	for i in 50:
		panel.show_view(["earlier", "notes", "talk"][i % 3])
		await stage.frames(2)
	panel.show_view("talk")
	await stage.frames(10)
	equal(panel.find_children("*", "", true, false).size(), nodes, "as many controls")
	equal(stage.core.changed.get_connections().size() + stage.shell.chat.changed.get_connections().size(),
		connected, "as many listeners")
