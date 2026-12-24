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
	var changes: Array = proposal.get("changes", [])
	if in_coach:
		# One that no longer waits (declined, expired) does not read as waiting.
		box.add_child(UI.caps("Changed" if status == "accepted" else "Proposed changes" if status == "pending" else "Proposal"))
		box.add_child(_changes(proposal.get("lines", []), changes))
	else:
		box.add_child(UI.caps("Updated" if status == "accepted" else "Proposed update" if status == "pending" else "Proposal"))
		for change in changes:
			box.add_child(UI.paragraph(str(change), "Lead", 1.3))
		var why := " ".join(PackedStringArray(proposal.get("evidence", [])))
		if why.is_empty():
			why = str(proposal.get("reason", ""))
		box.add_child(UI.paragraph(why, "Muted", 1.5))
		for line: Dictionary in proposal.get("lines", []):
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
	var yes := UI.button("Apply" if in_coach else "Accept", "Primary", func() -> void: answered.emit(id, true))
	var no := UI.button("Decline", "", func() -> void: answered.emit(id, false))
	yes.set_meta("focus_key", "accept " + id)
	no.set_meta("focus_key", "decline " + id)
	var buttons := UI.hbox(10, [UI.expand(yes), UI.expand(no)])
	box.add_child(buttons)
	if not in_coach:
		box.add_child(UI.paragraph("Nothing in the profile changes until you accept.", "SmallMuted"))


func _decided(box: Control, proposal: Dictionary, id: String) -> void:
	var line := UI.hbox(10, [UI.expand(UI.paragraph(str(proposal.get("status_text", "")), "SmallMuted", 1.4))])
	if proposal.get("can_undo", false):
		var undo := UI.button("Undo", "Pill", func() -> void: undo_wanted.emit(id))
		undo.set_meta("focus_key", "undo " + id)
		line.add_child(undo)
	box.add_child(line)
	var why_not := Format.text(proposal, "cannot_undo")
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


## A change of the calendar has its day, which stands in a column of its own.
func _changes(lines: Array, changes: Array) -> Control:
	if lines.is_empty():
		lines = changes.map(func(change: Variant) -> Dictionary: return {"text": str(change)})
	var list := UI.vbox(8)
	for line in lines:
		var words := UI.paragraph(str(line.text), "", 1.4)
		var day_text := Format.text(line, "day")
		if day_text.is_empty():
			list.add_child(words)
			_details(list, line)
			continue
		var day := UI.label(day_text, "Muted")
		day.custom_minimum_size.x = 92
		day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		list.add_child(UI.hbox(12, [day, words]))
		_details(list, line)
	return list
