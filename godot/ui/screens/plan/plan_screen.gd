extends Screen
## One plan, followed or not: its weeks' loads, the week that is open with its
## days, and beside them what the coach proposes for it. It changes through the
## coach, and as a whole through the menu at its name. `args.open` is the command
## that opens it, as the core offered it.

const SeasonBars := preload("res://ui/screens/plan/season_bars.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")

const SIDE_WIDTH := 340
## Under this height (design pixels) the bars are lower.
const LOW := 660.0
## Between the days of the open week, and inside a day's rectangle.
const DAY_GAP := 4
const DAY_PAD := 4

var _actions: PlanActions
## A plan has been shown: if there is none any more, it is gone.
var _had := false
## What takes the drags of the page that is being made.
var _drag: DragMove


func watched() -> Array[String]:
	return ["open_plan", "proposals"]


func layout_key() -> String:
	return ("narrow" if size.x < Tokens.NARROW else "wide") + (" low" if size.y < LOW else "")


func _ready() -> void:
	_actions = PlanActions.new(core, shell)
	add_child(_actions, false, Node.INTERNAL_MODE_BACK)
	super()
	# What a waiting proposal would do is told by the chat.
	shell.chat.changed.connect(queue_refresh)
	if args.has("open"):
		_open(args.open)


func _exit_tree() -> void:
	shell.chat.changed.disconnect(queue_refresh)
	core.act("close_plan")


## A plan that cannot be opened leaves the list to choose from.
func _open(command: Variant) -> void:
	var result: Dictionary = await core.send(command)
	if not result.get("ok", false) and is_inside_tree():
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", "The plan cannot be opened.")))
		shell.go("plans")


func escape() -> void:
	shell.go("plans")


func page_width() -> String:
	return "wide"


func compose() -> Control:
	var back := UI.button("‹ Plans", "Back", func() -> void: shell.go("plans"))
	back.set_meta("focus_key", "back")
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	var plan: Variant = core.object("open_plan").get("plan")
	if not plan is Dictionary:
		if _had:
			# It was deleted.
			shell.go.call_deferred("plans")
		return UI.margin(UI.vbox(12, [back, UI.label("Reading the plan…", "Muted")]), 24, 16)
	_had = true
	var narrow := layout_key().begins_with("narrow")
	_drag = DragMove.new(shell)
	var left := UI.vbox(10 if layout_key().ends_with("low") else 14, [back, _head(plan), _season(plan),
		_week(plan)])
	var side := _side(plan)
	var columns := BoxContainer.new()
	columns.vertical = narrow
	columns.add_theme_constant_override("separation", 24)
	columns.add_child(UI.expand(left))
	if not narrow:
		side.custom_minimum_size.x = SIDE_WIDTH
	side.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	columns.add_child(side)
	var page := UI.scroll(_drag.over(UI.margin(columns, 24, 16)))
	page.set_meta("scroll_key", "plan")
	return page


func _head(plan: Dictionary) -> Control:
	var title := UI.label(str(plan.name), "H1")
	title.name = "Title"
	title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	title.clip_text = true
	# As wide as the name, and no wider than there is room for.
	title.custom_minimum_size.x = minf(Draw.width(str(plan.name), Tokens.size("h1"), "medium") + 2.0,
		maxf(column_width() * 0.45, 200.0))
	var more := UI.button("…", "Quiet", Callable(), Tokens.BAR_BUTTON)
	more.name = "More"
	more.tooltip_text = "What can be done with this plan"
	more.set_meta("focus_key", "plan menu")
	more.pressed.connect(func() -> void: _actions.menu(more, plan))
	more.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.vbox(2, [UI.hbox(12, [title, more]), UI.paragraph(str(plan.facts_text), "Muted")])


func _season(plan: Dictionary) -> Control:
	var bars := SeasonBars.new(plan, int(plan.week.week), 135.0 if layout_key().ends_with("low") else 260.0)
	bars.name = "Season"
	bars.week_wanted.connect(shell.carry_out)
	for bar in bars.bars:
		_bar_takes(plan, bar)
	return UI.card("Weekly load, planned and done" if plan.is_followed else "Weekly load, planned", [bars], 8)


## A week's bar takes a session of another week on the same weekday, and opens
## the week while one is held over it.
func _bar_takes(plan: Dictionary, bar: SeasonBars.WeekBar) -> void:
	var week: Dictionary = bar.week
	var number := int(week.week)
	var open := number == int(plan.week.week)
	var days: Array = week.drop_days
	var place := DragMove.Target.new(bar)
	place.is_bar = true
	place.is_origin = func(data: Dictionary) -> bool: return data.week == number
	# No function of a place may name the place: the two would hold each other.
	var takes := func(data: Dictionary) -> bool: return data.week != number and data.weekday in days
	place.takes = takes
	if not open and not days.is_empty():
		var bar_texts := {}
		for day: Dictionary in plan.move_days:
			bar_texts[day.weekday] = str(day.bar_text)
		place.above = func(_data: Dictionary) -> String: return str(week.label)
		place.below = func(data: Dictionary) -> String:
			return str(week.hold_text) + (" · " + bar_texts[data.weekday] if takes.call(data) else "")
		place.hold = func(_data: Dictionary) -> void: shell.carry_out(week.open.command)
	place.drop = func(data: Dictionary) -> Dictionary:
		return {"move_plan_session": {"id": data.id, "week": number, "weekday": data.weekday}}
	_drag.target(place)


## A day of the open week takes the sessions the core says.
func _day_takes(plan: Dictionary, day: Dictionary, column: Control, frame: Control, rest: Control) -> void:
	var number := int(plan.week.week)
	var days: Array = plan.weeks[number - 1].drop_days
	var weekday := str(day.weekday)
	var place := DragMove.Target.new(column)
	place.frame = frame
	place.rest = rest
	place.is_sole = day.sessions.size() == 1
	var is_origin := func(data: Dictionary) -> bool:
		return data.week == number and data.weekday == weekday
	var takes := func(data: Dictionary) -> bool:
		return weekday in days and not is_origin.call(data)
	place.is_origin = is_origin
	place.takes = takes
	var holds := Format.text(day, "holds_text")
	place.above = func(data: Dictionary) -> String: return holds if takes.call(data) else ""
	place.drop = func(data: Dictionary) -> Dictionary:
		return {"move_plan_session": {"id": data.id, "week": number, "weekday": weekday}}
	_drag.target(place)


## The open week: its name and totals, what it is for, then its days.
func _week(plan: Dictionary) -> Control:
	var week: Dictionary = plan.week
	var heading := UI.label(str(week.heading_text), "Subtitle")
	heading.name = "Heading"
	var head := UI.hbox(12, [heading])
	var totals := Format.text(week, "totals_text")
	if totals:
		var said := UI.label(totals, "SmallMuted")
		said.size_flags_vertical = Control.SIZE_SHRINK_END
		head.add_child(said)
	head.add_child(UI.spacer())
	head.add_child(UndoLine.new(shell))
	var box := UI.vbox(6, [head])
	var about := Format.text(week, "about_text")
	if about:
		var words := UI.paragraph(about, "Muted")
		words.name = "AboutWeek"
		box.add_child(words)
	var row := UI.hbox(DAY_GAP)
	row.name = "Days"
	# Room to drop on in a week of rest.
	row.custom_minimum_size.y = 150
	for day: Dictionary in week.days:
		var date := Format.text(day, "date_text")
		var inside := UI.vbox(6)
		for session: Dictionary in day.sessions:
			var card := _session(plan, session)
			inside.add_child(card)
			_drag.lift(card, str(session.id), {"move": "plan", "week": int(session.week),
				"weekday": str(session.weekday)} if session.is_draggable else {})
			var where := Format.text(session, "calendar_text")
			if where:
				inside.add_child(UI.paragraph(where, "TinyMuted", 1.3))
		var empty := Format.text(day, "empty_text")
		var rest: Label = null
		if empty:
			rest = UI.label(empty, "TinyMuted")
			inside.add_child(rest)
		# Every day of the row has the same rectangle under its name, which holds
		# what it has and is what takes a session.
		var frame := UI.panel("Bare", inside)
		frame.name = "Frame"
		frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(StyleBoxEmpty.new(), DAY_PAD, DAY_PAD))
		frame.size_flags_vertical = Control.SIZE_EXPAND_FILL
		var column := UI.vbox(6, [UI.label(date if date else str(day.weekday_text), "TinyMuted"), frame])
		column.custom_minimum_size.x = 60
		row.add_child(UI.expand(column))
		_day_takes(plan, day, column, frame, rest)
	box.add_child(UI.margin(row, 0, 4, 0, 0))
	return box


## A session that is on the calendar is its card there, and does what that does;
## one that is not is a card of what the plan says.
func _session(plan: Dictionary, session: Dictionary) -> SessionCard:
	var card: Variant = session.card
	if card == null:
		var made := SessionCard.new({"title": session.title, "status": "planned",
			"numbers": {"duration": session.duration}, "load_label": session.load_label,
			"blocks": [] if session.workout == null else session.workout.blocks,
			"ride": null, "session": session.id})
		made.pressed.connect(_about.bind(plan, session))
		return made
	var made := SessionCard.new(card)
	if card.get("ride") != null:
		made.pressed.connect(func() -> void: RidePopup.open(shell, core, str(card.ride)))
	else:
		var date := Format.text(session, "calendar_date")
		made.pressed.connect(func() -> void:
			PlannedPopup.open(shell, core, card, date, {"plan": plan, "session": session}))
	return made


## What the plan says of a session, to be read.
func _about(plan: Dictionary, session: Dictionary) -> void:
	var close := UI.icon_button("×", "Close", func() -> void: shell.close_popover(), 22)
	var title := UI.paragraph(str(session.title), "Title", 1.2)
	var box := UI.vbox(12, [UI.hbox(16, [UI.expand(title), close]), UI.label(str(session.facts_text), "Muted")])
	var notes := Format.text(session, "notes").strip_edges()
	if notes:
		box.add_child(UI.paragraph(notes, "", 1.45))
	var workout: Variant = session.workout
	if workout != null:
		box.add_child(ProfileView.new(workout.blocks, 110, 1.0, 1.0, str(workout.sentence)))
		box.add_child(UI.paragraph(str(workout.sentence), "SmallMuted", 1.4))
	if session.is_draggable:
		var places := PlanMove.new(plan, session)
		places.visible = false
		places.chosen.connect(func(command: Dictionary) -> void:
			shell.close_popover()
			shell.carry_out(command))
		var move := UI.button("Move to", "", func() -> void: places.visible = not places.visible)
		move.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		box.add_child(move)
		box.add_child(places)
	shell.open_popover(Popover.new(box, 620.0))


func _side(plan: Dictionary) -> Control:
	var side := UI.vbox(12)
	for proposal: Dictionary in core.object("proposals").get("pending", []):
		if not str(plan.id) in proposal.get("plans", []):
			continue
		var id := str(proposal.id)
		shell.chat.want_preview(id)
		var card := ProposalPanel.new(proposal, "coach", shell.chat.previews.get(id, {}),
			shell.chat.unfolded.has(id))
		card.preview_toggled.connect(shell.chat.unfold)
		card.answered.connect(func(id: String, accept: bool) -> void:
			core.act("accept" if accept else "decline", {"id": id} if accept else {"id": id, "note": ""}))
		side.add_child(card)
	var edit := UI.button("Edit plan", "", func() -> void: shell.go("plan_grid", {"open": str(plan.id)}),
		Tokens.TARGET_LARGE)
	edit.name = "Edit"
	edit.set_meta("focus_key", "edit plan")
	edit.disabled = not shell.is_ready_for_commands()
	side.add_child(edit)
	if not plan.is_followed:
		var follow := _follow_button(plan)
		if follow:
			side.add_child(follow)
	side.add_child(_ask_button(str(plan.name), plan.is_followed))
	var notes := Format.text(plan, "notes").strip_edges()
	if notes:
		# The core's first line of them.
		var read := UI.button("Read all", "Link", _read_notes.bind(notes), 24)
		read.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		read.set_meta("focus_key", "read notes")
		side.add_child(UI.card("The plan's notes",
			[UI.paragraph(Format.text(plan, "notes_start_text"), "SmallMuted", 1.4), read], 6))
	return side


func _follow_button(plan: Dictionary) -> Button:
	for one: Dictionary in plan.offers:
		if one.action != CoreTypes.Action.FOLLOW:
			continue
		var offer := CoreTypes.Offer.new(one)
		var button := UI.button("Follow this plan…", "Primary", func() -> void: _actions.press(offer, plan),
			Tokens.TARGET_MAIN)
		button.name = "Follow"
		button.disabled = offer.refused_text != null or not shell.is_ready_for_commands()
		button.tooltip_text = "" if offer.refused_text == null else str(offer.refused_text)
		button.set_meta("focus_key", "follow")
		return button
	return null


func _ask_button(plan_name: String, is_followed: bool) -> Button:
	var ask := UI.button("Ask the coach to change this plan", "Primary" if is_followed else "",
		func() -> void:
			if shell.chat.draft.is_empty():
				shell.chat.draft = "About my plan “%s”: " % plan_name
			shell.go("home", {"coach": true}), Tokens.TARGET_LARGE)
	ask.name = "Ask"
	ask.set_meta("focus_key", "ask the coach")
	return ask


func _read_notes(notes: String) -> void:
	var close := UI.icon_button("×", "Close", func() -> void: shell.close_popover(), 22)
	var box := UI.vbox(12, [UI.hbox(16, [UI.expand(UI.label("The plan's notes", "Title")), close])])
	for line in notes.split("\n", false):
		box.add_child(UI.paragraph(line, "", 1.45))
	shell.open_popover(Popover.new(box, 620.0))
