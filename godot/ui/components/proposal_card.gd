class_name ProposalCard
extends PanelContainer
## A change that waits for the rider: what would change, why, and the answer.

signal answered(id: String, accept: bool)
## To take back a change that was carried out.
signal undo_wanted(id: String)
## To unfold or fold what the change would do.
signal preview_toggled(id: String)


## `style` "coach" is the well of the coach panel; "profile" the accented card of
## the rider screen.
## `freely`: it was carried out without asking.
## `preview` is what a waiting proposal would do, shown when `unfolded`.
func _init(proposal: Dictionary, style := "coach", freely := false, preview := {},
		unfolded := false) -> void:
	var in_coach := style == "coach"
	theme_type_variation = "Well" if in_coach else "CardAccent"
	var box := UI.vbox(10 if in_coach else 14)
	add_child(box)
	var status := str(proposal.get("status", "pending"))
	var changes: Array = proposal.get("changes", [])
	if in_coach:
		box.add_child(UI.caps("Changed" if status == "accepted" else "Proposed changes"))
		box.add_child(_changes(proposal.get("lines", []), changes))
	else:
		box.add_child(UI.caps("Updated" if status == "accepted" else "Proposed update"))
		for change in changes:
			box.add_child(UI.paragraph(str(change), "Lead", 1.3))
		var why := " ".join(PackedStringArray(proposal.get("evidence", [])))
		if why.is_empty():
			why = str(proposal.get("reason", ""))
		box.add_child(UI.paragraph(why, "Muted", 1.5))
	var id := str(proposal.get("id", ""))
	if status != "pending":
		_decided(box, proposal, id, freely)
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


func _decided(box: Control, proposal: Dictionary, id: String, freely: bool) -> void:
	var status := str(proposal.get("status", ""))
	var said: String = {"accepted": "Done by your coach." if freely else "Applied.",
		"declined": "Declined. Nothing changed.",
		"expired": "Expired. Nothing changed."}.get(status, status.capitalize())
	if Format.text(proposal, "closed_because"):
		said = "Closed: %s. Nothing changed." % str(proposal.closed_because).trim_suffix(".")
	if proposal.get("undone_at_unix_ms") != null:
		said = "Undone: it is as it was before."
	var line := UI.hbox(10, [UI.expand(UI.label(said, "SmallMuted"))])
	if proposal.get("can_undo", false):
		var undo := UI.button("Undo", "Pill", func() -> void: undo_wanted.emit(id))
		undo.set_meta("focus_key", "undo " + id)
		line.add_child(undo)
	box.add_child(line)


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
			continue
		var day := UI.label(day_text, "Muted")
		day.custom_minimum_size.x = 92
		day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		list.add_child(UI.hbox(12, [day, words]))
	return list
