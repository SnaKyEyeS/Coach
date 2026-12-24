class_name ProposalPanel
extends PanelContainer
## A change that waits for the rider: what would change, why, and the answer.

signal answered(id: String, accept: bool)
## To take back a change that was carried out.
signal undo_wanted(id: String)
## To unfold or fold what the change would do.
signal preview_toggled(id: String)


## `style` "coach" is the well of the coach panel; "profile" the accented card of
## the rider screen.
## `preview` is what a waiting proposal would do, shown when `unfolded`.
func _init(proposal: Dictionary, style := "coach", preview := {},
		unfolded := false) -> void:
	var in_coach := style == "coach"
	theme_type_variation = "Well" if in_coach else "CardAccent"
	var box := UI.vbox(10 if in_coach else 14)
	add_child(box)
	var status := str(proposal.get("status", "pending"))
	var lines: Array = proposal.get("lines", [])
	var fallen: Array = proposal.get("fallen", [])
	if in_coach:
		# One that no longer waits (declined, expired) does not read as waiting.
		box.add_child(UI.caps("Changed" if status == "accepted" else "Proposed changes" if status == "pending" else "Proposal"))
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
	var buttons := UI.hbox(10)
	for offer: Dictionary in proposal.get("offers", []):
		var action := str(offer.action)
		if not action in [CoreTypes.Action.ACCEPT, CoreTypes.Action.DECLINE]:
			continue
		var accept := action == CoreTypes.Action.ACCEPT
		var button := _offered(offer, "Primary" if accept else "", func() -> void: answered.emit(id, accept))
		# The coach panel's word for it, as designed.
		if accept and in_coach:
			button.text = "Apply"
		button.set_meta("focus_key", "%s %s" % [action, id])
		buttons.add_child(UI.expand(button))
	box.add_child(buttons)
	if not in_coach:
		box.add_child(UI.paragraph("Nothing in the profile changes until you accept.", "SmallMuted"))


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
		var before := Format.text(field, "before")
		var after := Format.text(field, "after")
		into.add_child(UI.paragraph("%s: %s → %s" % [field.name, before if before else "nothing",
			after if after else "nothing"], "SmallMuted", 1.4))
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
