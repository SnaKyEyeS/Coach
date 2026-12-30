class_name ProposalPanel
extends PanelContainer
## A change that waits for the rider: what would change, why, and the answer.

signal answered(id: String, accept: bool)
## To take back a change that was carried out.
signal undo_wanted(id: String)
## To unfold or fold what the change would do.
signal preview_toggled(id: String)
## "Answer…" was pressed, or left again with nothing sent.
signal answer_opened(id: String)
signal answer_left(id: String)
## What stands in the answer's field.
signal answer_typed(id: String, words: String)
## Declines the proposal with these words.
signal answered_in_words(id: String, words: String)

## Longest answer in words, in characters: what the coach is told again later is
## cut there.
const LONGEST_ANSWER := 500
const CAPTION := "Declines this and tells your coach why."
const CUT := "Shortened to %d characters." % LONGEST_ANSWER
## The height of the buttons and the field of a card in the drawer.
const SLIM := 32

## `style` "coach" is the well of the coach panel; "profile" the accented card of
## the rider screen.
## `preview` is what a waiting proposal would do, shown when `unfolded`.
## `talk` is given in the drawer, where the coach's reason comes first and a
## proposal can be answered in words: {"open": whether the field is up, "draft"}.
func _init(proposal: Dictionary, style := "coach", preview := {},
		unfolded := false, talk: Variant = null) -> void:
	var in_coach := style == "coach"
	theme_type_variation = "Well" if in_coach else "CardAccent"
	var box := UI.vbox(10 if in_coach else 14)
	add_child(box)
	var status := str(proposal.get("status", "pending"))
	var lines: Array = proposal.get("lines", [])
	var fallen: Array = proposal.get("fallen", [])
	var closed := Format.text(proposal, "closed_text")
	if talk != null and not closed.is_empty():
		box.add_child(_closed(closed))
		return
	if in_coach:
		var why := _why(proposal) if talk != null and status == "pending" else ""
		if why.is_empty():
			# One that no longer waits (declined, expired) does not read as waiting.
			box.add_child(UI.caps("Changed" if status == "accepted" else "Proposed changes" if status == "pending" else "Proposal"))
		else:
			box.add_child(UI.paragraph(why, "", 1.45))
		box.add_child(_changes(lines, fallen))
	else:
		box.add_child(UI.caps("Updated" if status == "accepted" else "Proposed update" if status == "pending" else "Proposal"))
		for entry: Array in _in_place(lines, fallen):
			box.add_child(UI.paragraph(str(entry[0].text), "Lead", 1.3) if entry[1].is_empty()
				else _struck(str(entry[0].text), str(entry[1])))
		var why := " ".join(PackedStringArray(proposal.get("evidence", [])))
		if why.is_empty():
			why = str(proposal.get("reason", ""))
		box.add_child(UI.paragraph(why, "Muted", 1.5))
		for line: Dictionary in lines:
			_details(box, line)
	for warning in proposal.get("warnings", []):
		var said := UI.paragraph(str(warning), "", 1.4)
		said.add_theme_color_override("font_color", Tokens.c("warning"))
		box.add_child(said)
	var id := str(proposal.get("id", ""))
	if status != "pending":
		_decided(box, proposal, id)
		return
	if not preview.is_empty() and (preview.get("plan") != null
			or not Array(preview.get("sessions", [])).is_empty()):
		var toggle := UI.button("Hide the details" if unfolded else "See what it changes", "Pill",
			func() -> void: preview_toggled.emit(id))
		toggle.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		toggle.set_meta("focus_key", "preview " + id)
		box.add_child(toggle)
		if unfolded:
			box.add_child(ProposalPreview.new(preview))
	if talk != null and talk.open:
		box.add_child(_answer_row(id, str(talk.draft)))
		return
	var height := Tokens.TARGET if talk == null else SLIM
	var buttons := UI.hbox(10 if talk == null else 8)
	var can_decline := false
	for offer: Dictionary in proposal.get("offers", []):
		var action := str(offer.action)
		if not action in [CoreTypes.Action.ACCEPT, CoreTypes.Action.DECLINE]:
			continue
		var accept := action == CoreTypes.Action.ACCEPT
		var button := _offered(offer, "Primary" if accept else "", func() -> void: answered.emit(id, accept))
		button.custom_minimum_size.y = height
		can_decline = can_decline or not accept
		button.set_meta("focus_key", "%s %s" % [action, id])
		buttons.add_child(UI.expand(button))
	if talk != null and can_decline:
		var answer := UI.button("Answer…", "", func() -> void: answer_opened.emit(id), height)
		answer.set_meta("focus_key", "answer " + id)
		buttons.add_child(UI.expand(answer))
	box.add_child(buttons)
	if not in_coach:
		box.add_child(UI.paragraph("Nothing in the profile changes until you apply.", "SmallMuted"))


## Why the coach proposes it: its reason, else what it rests on.
static func _why(proposal: Dictionary) -> String:
	var reason := str(proposal.get("reason", "")).strip_edges()
	return reason if reason else " ".join(PackedStringArray(proposal.get("evidence", [])))


## All that is left of one declined with words, on one line.
func _closed(words: String) -> Label:
	var label := UI.label(words, "SmallMuted")
	label.clip_text = true
	label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	label.tooltip_text = words
	label.mouse_filter = Control.MOUSE_FILTER_PASS
	return label


## In the buttons' place: a field for why not, sent with Enter or the arrow, and
## the way back.
func _answer_row(id: String, draft: String) -> Control:
	var field := GrowingField.new(SLIM)
	field.longest = LONGEST_ANSWER
	field.put(draft)
	field.set_meta("focus_key", "answer field " + id)
	field.set_meta("answer_of", id)
	# The caption says that a paste was cut, in its own place.
	var caption := UI.label(CAPTION, "TinyMuted")
	field.typed.connect(func(words: String) -> void:
		if words.length() < LONGEST_ANSWER:
			caption.text = CAPTION
		answer_typed.emit(id, words.left(LONGEST_ANSWER)))
	field.cut.connect(func(count: int) -> void:
		# One letter too many is typing, not a paste.
		if count > 1:
			caption.text = CUT)
	var send_it := func() -> void:
		var words := field.text.left(LONGEST_ANSWER).strip_edges()
		if not words.is_empty():
			answered_in_words.emit(id, words)
	field.submitted.connect(send_it)
	# As it grows at the thread's end, the whole of it stays in sight.
	field.resized.connect(func() -> void:
		if field.has_focus() and field.size.y > SLIM:
			_show_whole.call_deferred(caption))
	UI.expand(field)
	var send := UI.button("→", "Primary", send_it, SLIM)
	send.custom_minimum_size.x = SLIM
	send.add_theme_font_size_override("font_size", 16)
	send.tooltip_text = "Send"
	send.size_flags_vertical = Control.SIZE_SHRINK_END
	send.set_meta("focus_key", "answer send " + id)
	send.set_meta("answer_of", id)
	var back := UI.icon_button("×", "Back", func() -> void: answer_left.emit(id), 18)
	back.custom_minimum_size = Vector2(28, SLIM)
	back.size_flags_vertical = Control.SIZE_SHRINK_END
	back.set_meta("focus_key", "answer back " + id)
	back.set_meta("answer_of", id)
	for state in ["normal", "hover", "pressed"]:
		back.add_theme_stylebox_override(state, StyleBoxEmpty.new())
	# Little between them: the caption then fits in the thread's margin, and
	# nothing above has to give way.
	return UI.vbox(3, [UI.hbox(6, [field, send, back]), caption])


## Scrolls the thread so that `last` is seen.
func _show_whole(last: Control) -> void:
	var around := get_parent()
	while around != null and not around is ScrollContainer:
		around = around.get_parent()
	if around != null and last.is_inside_tree():
		(around as ScrollContainer).ensure_control_visible(last)


## A button in the core's words, off with its reason if it is refused.
func _offered(offer: Dictionary, variation: String, pressed: Callable) -> Button:
	var button := UI.button(str(offer.label), variation, pressed)
	var refused := Format.text(offer, "refused_text")
	button.disabled = not refused.is_empty()
	button.tooltip_text = refused
	return button


func _decided(box: Control, proposal: Dictionary, id: String) -> void:
	var line := UI.hbox(10, [UI.expand(UI.paragraph(str(proposal.get("status_text", "")), "SmallMuted", 1.4))])
	var why_not := ""
	for offer: Dictionary in proposal.get("offers", []):
		if str(offer.action) != CoreTypes.Action.UNDO:
			continue
		why_not = Format.text(offer, "refused_text")
		if why_not.is_empty():
			var undo := _offered(offer, "Pill", func() -> void: undo_wanted.emit(id))
			undo.set_meta("focus_key", "undo " + id)
			line.add_child(undo)
	box.add_child(line)
	if why_not:
		box.add_child(UI.paragraph(why_not, "SmallMuted", 1.4))


## What a line changes, field by field, and the workout as it was and would be:
## what is accepted is what is shown.
func _details(into: Control, line: Dictionary) -> void:
	for field: Dictionary in line.get("fields", []):
		into.add_child(UI.paragraph(str(field.text), "SmallMuted", 1.4))
	var workout: Variant = line.get("workout")
	if not workout is Dictionary:
		return
	for side in [["Now", workout.get("before")], ["New", workout.get("after")]]:
		var one: Variant = side[1]
		if one == null:
			continue
		var words := Format.text(one, "sentence")
		if words:
			into.add_child(UI.paragraph("%s: %s" % [side[0], words], "SmallMuted", 1.4))
		if not one.get("blocks", []).is_empty():
			into.add_child(ProfileView.new(one.blocks, 40, 2.0, 2.0, "%s workout profile" % side[0]))


## The lines and the ones that fell out of the proposal, each where it stood at
## first: [line, why it fell or ""].
static func _in_place(lines: Array, fallen: Array) -> Array:
	var all: Array = lines.map(func(line: Dictionary) -> Array: return [line, ""])
	var gone := fallen.duplicate()
	gone.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.place < b.place)
	for one: Dictionary in gone:
		all.insert(mini(int(one.place), all.size()), [one.line, str(one.because_text)])
	return all


## A line that is no longer part of it: struck through, with the reason under it.
func _struck(text: String, because: String) -> Control:
	var words := RichTextLabel.new()
	words.bbcode_enabled = true
	words.fit_content = true
	words.scroll_active = false
	words.mouse_filter = Control.MOUSE_FILTER_IGNORE
	words.add_theme_color_override("default_color", Tokens.c("muted"))
	words.text = "[s]%s[/s]" % text.replace("[", "[lb]")
	var box := UI.vbox(2, [words, UI.paragraph(because, "TinyMuted", 1.3)])
	return box


## A change of the calendar has its day, which stands in a column of its own.
## What fell out has no details: it would not be done.
func _changes(lines: Array, fallen: Array) -> Control:
	var list := UI.vbox(8)
	for entry: Array in _in_place(lines, fallen):
		var line: Dictionary = entry[0]
		var gone := not str(entry[1]).is_empty()
		var words: Control = _struck(str(line.text), entry[1]) if gone else UI.paragraph(str(line.text), "", 1.4)
		var day_text := Format.text(line, "date_text")
		if day_text:
			var day := UI.label(day_text, "Muted")
			day.custom_minimum_size.x = 92
			day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
			words = UI.hbox(12, [day, UI.expand(words)])
		list.add_child(words)
		if not gone:
			_details(list, line)
	return list
