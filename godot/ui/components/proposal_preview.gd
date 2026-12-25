class_name ProposalPreview
extends VBoxContainer
## What a waiting proposal would do to the calendar, every number as the core
## worked it out: the plan it adds, what stays, the weeks before and after, and
## the sessions themselves.

func _init(preview: Dictionary) -> void:
	add_theme_constant_override("separation", 8)
	var plan: Variant = preview.get("plan")
	if plan != null:
		add_child(UI.paragraph(str(plan.name), "Lead", 1.3))
		add_child(UI.paragraph(str(plan.facts_text), "SmallMuted", 1.4))
	for sentence in preview.get("summary", []):
		add_child(UI.paragraph(str(sentence), "SmallMuted", 1.4))
	var weeks: Array = preview.get("weeks", [])
	if not weeks.is_empty():
		add_child(UI.caps("Weeks"))
		for week in weeks:
			add_child(UI.vbox(2, [UI.paragraph(str(week.head_text), "", 1.3),
				UI.paragraph(str(week.change_text), "SmallMuted", 1.4)]))
	var sessions: Array = preview.get("sessions", [])
	if not sessions.is_empty():
		add_child(UI.caps("Sessions"))
		for session in sessions:
			add_child(UI.vbox(2, [UI.paragraph(str(session.title), "", 1.3),
				UI.paragraph(str(session.facts_text), "SmallMuted", 1.4)]))
	var rest := Format.text(preview, "not_listed_text")
	if rest:
		add_child(UI.paragraph(rest, "SmallMuted"))
