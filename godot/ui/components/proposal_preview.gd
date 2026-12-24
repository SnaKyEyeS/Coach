class_name ProposalPreview
extends VBoxContainer
## What a waiting proposal would do to the calendar, every number as the core
## worked it out: the plan it adds, what stays, the weeks before and after, and
## the sessions themselves.

const WHAT := {"added": "new", "removed": "removed", "changed": "changed"}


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
				UI.paragraph("%s, was %s" % [_load(week.after), _load(week.before)], "SmallMuted", 1.4)]))
	var sessions: Array = preview.get("sessions", [])
	if not sessions.is_empty():
		add_child(UI.caps("Sessions"))
		for session in sessions:
			var facts := PackedStringArray([str(session.day), WHAT.get(str(session.change), "")])
			if session.get("from_day") != null:
				facts.append("was " + str(session.from_day))
			if session.get("duration") != null:
				facts.append(Format.span(session.duration))
			if session.get("load") != null:
				facts.append("load " + Format.whole(session.load))
			add_child(UI.vbox(2, [UI.paragraph(str(session.title), "", 1.3),
				UI.paragraph(" · ".join(facts), "SmallMuted", 1.4)]))
	if float(preview.get("sessions_not_listed", 0)) > 0:
		add_child(UI.paragraph("And %s more sessions." % Format.whole(preview.sessions_not_listed), "SmallMuted"))


static func _load(week: Dictionary) -> String:
	if float(week.sessions) == 0:
		return "nothing"
	return "%s %s · %s · load %s" % [Format.whole(week.sessions),
		"session" if float(week.sessions) == 1 else "sessions", Format.span(week.duration), Format.whole(week.load)]
