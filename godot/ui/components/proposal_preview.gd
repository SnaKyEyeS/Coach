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
		var about := PackedStringArray()
		if plan.get("goal") != null:
			about.append(str(plan.goal))
		about.append(Format.whole(plan.sessions) + " sessions")
		add_child(UI.paragraph(" · ".join(about), "SmallMuted", 1.4))
	for sentence in preview.get("summary", []):
		add_child(UI.paragraph(str(sentence), "SmallMuted", 1.4))
	var weeks: Array = preview.get("weeks", [])
	if not weeks.is_empty():
		add_child(UI.caps("Weeks"))
		for week in weeks:
			var head := "Week of " + str(week.label)
			if week.get("phase") != null:
				head += " · " + str(week.phase)
			add_child(UI.vbox(2, [UI.paragraph(head, "", 1.3),
				UI.paragraph("%s, was %s" % [week.after.text, week.before.text], "SmallMuted", 1.4)]))
	var sessions: Array = preview.get("sessions", [])
	if not sessions.is_empty():
		add_child(UI.caps("Sessions"))
		for session in sessions:
			var facts := PackedStringArray([str(session.day), str(session.change_text)])
			if session.get("from_day") != null:
				facts.append("was " + str(session.from_day))
			if session.get("duration") != null:
				facts.append(Format.span(session.duration))
			if session.get("load") != null:
				facts.append("load " + Format.whole(session.load))
			add_child(UI.vbox(2, [UI.paragraph(str(session.title), "", 1.3),
				UI.paragraph(" · ".join(facts), "SmallMuted", 1.4)]))
	var rest := Format.text(preview, "not_listed_text")
	if rest:
		add_child(UI.paragraph(rest, "SmallMuted"))
