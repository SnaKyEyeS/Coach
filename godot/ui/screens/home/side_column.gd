extends BoxContainer
## The next (or today's) session, the coach and the goals. A column beside the
## calendar, a row above it when the window is narrow.

signal ride_wanted(choice: Variant)
signal workouts_wanted
signal screen_wanted(screen: String)
## A plan is to be opened; the command is the core's.
signal plan_wanted(command: Variant)
## Opens the coach panel; `text` is put in its input.
signal coach_wanted(text: String)

const PROMPTS := ["I can't ride on Friday", "How was last week?", "Plan a new goal"]


func _init(core: CoreProxy, chat: CoachChat, in_a_row: bool) -> void:
	vertical = not in_a_row
	add_theme_constant_override("separation", 16)
	var cards := [_first_steps(core), _next(core.object("calendar")), _coach(core, chat, core.object("calendar").get("coach_line")), _goals(core.object("plan"))]
	for card in cards:
		if card:
			if in_a_row:
				UI.expand(card)
				card.custom_minimum_size.x = 200
				card.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
			add_child(card)


## What is missing before a first ride can be held to a target, while it is.
func _first_steps(core: CoreProxy) -> Control:
	var devices := core.object("devices")
	var rider := core.object("rider")
	var steps: Array = []
	if devices.has("remembered") and devices.remembered.is_empty():
		steps.append(UI.button("Connect your trainer and sensors", "",
			func() -> void: screen_wanted.emit("devices")))
	var has_ftp: bool = rider.get("figures", []).any(
		func(f: Dictionary) -> bool: return f.field == "ftp_w" and f.get("current") != null)
	if rider.has("figures") and not has_ftp:
		steps.append(UI.button("Set your weight and FTP", "",
			func() -> void: screen_wanted.emit("rider")))
	return null if steps.is_empty() else UI.card("To get started", steps)


func _next(calendar: Dictionary) -> Control:
	var next: Variant = calendar.get("next")
	var done_today: bool = calendar.get("is_today_done", false)
	var parts: Array = []
	var heading: String = next.heading_text if next else "Next session"
	if done_today:
		var line := UI.hbox(8, [DeviceStatus.Dot.new(Tokens.c("good"), false), UI.label("Today's session is done")])
		line.get_child(1).add_theme_color_override("font_color", Tokens.c("good"))
		parts.append(line)
	if next:
		parts.append(UI.paragraph(next.title, "Title", 1.2))
		var workout: Variant = next.get("workout")
		parts.append(UI.paragraph(str(next.facts_text), "Muted", 1.45))
		if workout:
			parts.append(ProfileView.new(workout.blocks, 64, 2.0, 2.0, "Workout profile"))
	else:
		parts.append(UI.paragraph("Nothing is planned.", "Muted"))
	var buttons := UI.vbox(10)
	if next:
		buttons.add_child(UI.button("Ride", "Primary",
			func() -> void: ride_wanted.emit({"session": next.id}), Tokens.TARGET_LARGE))
	var free := UI.button("Free ride", "", func() -> void: ride_wanted.emit("free"), Tokens.TARGET_LARGE)
	var other := UI.button("Another workout", "", func() -> void: workouts_wanted.emit(), Tokens.TARGET_LARGE)
	buttons.add_child(UI.flow(10, [UI.expand(other), UI.expand(free)]))
	parts.append(buttons)
	return UI.card(heading, parts)


func _coach(core: CoreProxy, chat: CoachChat, line: Variant) -> Control:
	var parts: Array = []
	if chat and chat.broken():
		var gone := UI.paragraph(chat.broken(), "", 1.45)
		gone.add_theme_color_override("font_color", Tokens.c("warning"))
		parts.append(gone)
		var again := UI.button("Start it again", "Pill", func() -> void: chat.restart())
		again.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		again.set_meta("focus_key", "start the coach again")
		parts.append(again)
	# The core's line of the coach; before there is one, the last thing said here.
	var word := str(line.text) if line else (chat.last_word() if chat else "")
	if word:
		var said := UI.paragraph(word.get_slice("\n", 0).replace("**", ""), "", 1.5)
		said.max_lines_visible = 4
		said.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		parts.append(said)
	# A change he made without asking is taken back from here too.
	if line and line.get("undo") != null:
		var id := str(line.undo)
		var undo := UI.button("Undo", "Pill", func() -> void: core.act("undo", {"id": id}))
		undo.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		undo.set_meta("focus_key", "undo the coach's change")
		parts.append(undo)
	var ask := UI.button("Ask your coach…", "Field", func() -> void: coach_wanted.emit(""), Tokens.TARGET_LARGE)
	ask.alignment = HORIZONTAL_ALIGNMENT_LEFT
	ask.mouse_default_cursor_shape = Control.CURSOR_IBEAM
	var arrow := UI.label("→")
	arrow.add_theme_color_override("font_color", Tokens.c("accent"))
	arrow.set_anchors_preset(Control.PRESET_RIGHT_WIDE)
	arrow.offset_left = -30
	arrow.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	ask.add_child(arrow)
	parts.append(ask)
	var pills := UI.flow(8)
	for prompt in PROMPTS:
		pills.add_child(UI.button(prompt, "Pill", func() -> void: coach_wanted.emit(prompt)))
	parts.append(pills)
	return UI.card("Coach", parts)


## The goal of every plan that is followed, the nearest first; each opens its
## plan.
func _goals(plan: Dictionary) -> Control:
	var goals: Array = plan.get("goals", [])
	if goals.is_empty():
		return null
	var all := UI.button("All plans", "Link", func() -> void: screen_wanted.emit("plans"), 24)
	all.set_meta("focus_key", "all plans")
	var head := UI.caps(str(plan.goals_title_text))
	head.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var parts: Array = [UI.hbox(10, [UI.expand(head), all])]
	for goal: Dictionary in goals:
		var words := UI.vbox(2, [UI.paragraph(str(goal.name), "Subtitle", 1.3)])
		var dates := PackedStringArray()
		for key: String in ["goal_date_text", "days_to_goal_text"]:
			if Format.text(goal, key):
				dates.append(Format.text(goal, key))
		for line: String in [" · ".join(dates), Format.text(goal, "plan_text")]:
			if line:
				words.add_child(UI.paragraph(line, "Muted"))
		var row := Pressable.new(words, 0, 2)
		row.name = "Goal " + str(goal.plan)
		row.set_meta("focus_key", "goal " + str(goal.plan))
		var command: Variant = goal.open.command
		row.pressed.connect(func() -> void: plan_wanted.emit(command))
		parts.append(row)
	return UI.card("", parts, 8)
