class_name ProposalCard
extends PanelContainer
## A change that waits for the rider: what would change, why, and the answer.

signal answered(id: String, accept: bool)


## `style` "coach" is the well of the coach panel; "profile" the accented card of
## the rider screen.
func _init(proposal: Dictionary, style := "coach") -> void:
	var in_coach := style == "coach"
	theme_type_variation = "Well" if in_coach else "CardAccent"
	var box := UI.vbox(10 if in_coach else 14)
	add_child(box)
	var status := str(proposal.get("status", "pending"))
	var changes: Array = proposal.get("changes", [])
	if in_coach:
		box.add_child(UI.caps("Proposed changes"))
		box.add_child(_changes(changes))
	else:
		box.add_child(UI.caps("Proposed update"))
		for change in changes:
			box.add_child(UI.paragraph(str(change), "Lead", 1.3))
		var why := " ".join(PackedStringArray(proposal.get("evidence", [])))
		if why.is_empty():
			why = str(proposal.get("reason", ""))
		box.add_child(UI.paragraph(why, "Muted", 1.5))
	if status != "pending":
		var said: String = {"accepted": "Applied.", "declined": "Declined. Nothing changed.",
			"expired": "Expired. Nothing changed."}.get(status, status.capitalize())
		box.add_child(UI.label(said, "SmallMuted"))
		return
	var id := str(proposal.get("id", ""))
	var yes := UI.button("Apply" if in_coach else "Accept", "Primary", func() -> void: answered.emit(id, true))
	var no := UI.button("Decline", "", func() -> void: answered.emit(id, false))
	yes.set_meta("focus_key", "accept " + id)
	no.set_meta("focus_key", "decline " + id)
	var buttons := UI.hbox(10, [UI.expand(yes), UI.expand(no)])
	box.add_child(buttons)
	if not in_coach:
		box.add_child(UI.paragraph("Nothing in the profile changes until you accept.", "SmallMuted"))


## The core writes a change of the calendar as "Fri 25 Dec: what happens"; the
## day then stands in a column of its own. Any other line is shown whole.
func _changes(changes: Array) -> Control:
	var dated := RegEx.create_from_string("^((?:Mon|Tue|Wed|Thu|Fri|Sat|Sun) \\d{1,2} \\w{3}): (.+)$")
	var list := UI.vbox(8)
	for change in changes:
		var found := dated.search(str(change))
		if not found:
			list.add_child(UI.paragraph(str(change), "", 1.4))
			continue
		var day := UI.label(found.get_string(1), "Muted")
		day.custom_minimum_size.x = 92
		day.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		list.add_child(UI.hbox(12, [day, UI.paragraph(found.get_string(2), "", 1.4)]))
	return list
