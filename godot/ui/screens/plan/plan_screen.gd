extends Screen
## The plan that is followed: the season's weeks, the one that is open with its
## days, and beside them what the coach proposes for it. It changes through the
## coach only.

const SeasonBars := preload("res://ui/screens/plan/season_bars.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const SessionPopover := preload("res://ui/screens/home/session_popover.gd")

const SIDE_WIDTH := 340
## Under this height (design pixels) the bars are lower.
const LOW := 660.0

## The questions that are open before an offer is sent.
var _asking := {}
var _popover: Popover
var _save: FileDialog
var _export := ""


func watched() -> Array[String]:
	return ["plan", "plan_week", "proposals", "review"]


func layout_key() -> String:
	return ("narrow" if size.x < Tokens.NARROW else "wide") + (" low" if size.y < LOW else "")


func _ready() -> void:
	super()
	core.act("open_plan_week", {"date": null})


func _exit_tree() -> void:
	core.act("close_plan_week")


func _on_changed(area: String) -> void:
	if area == "review":
		_sync_popover()
	else:
		super(area)


func compose() -> Control:
	var plan := core.object("plan")
	var active: Variant = plan.get("active")
	var back := UI.button("‹ Calendar", "Back", func() -> void: shell.go("home"))
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	if not active:
		var none := UI.vbox(12, [back, UI.label("No plan is followed", "Title"), _ask_button("")])
		return UI.margin(none, 24, 16)
	var narrow := layout_key().begins_with("narrow")
	var week: Variant = core.object("plan_week").get("week")
	var left := UI.vbox(10 if layout_key().ends_with("low") else 14, [back, _head(active), _season(active, week)])
	if week is Dictionary:
		left.add_child(_week(week))
	var side := _side(plan, active)
	var columns := BoxContainer.new()
	columns.vertical = narrow
	columns.add_theme_constant_override("separation", 24)
	columns.add_child(UI.expand(left))
	if not narrow:
		side.custom_minimum_size.x = SIDE_WIDTH
	side.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	columns.add_child(side)
	var page := UI.scroll(UI.margin(columns, 24, 16))
	page.set_meta("scroll_key", "plan")
	return page


func _head(active: Dictionary) -> Control:
	var goal: Variant = active.get("goal")
	var title := str(goal.name) if goal else str(active.name)
	return UI.vbox(2, [UI.caps("Plan"), UI.paragraph(title, "H1", 1.2),
		UI.paragraph(Format.text(active, "facts_text"), "Muted")])


func _season(active: Dictionary, week: Variant) -> Control:
	var open := str(week.monday_date) if week is Dictionary else ""
	var bars := SeasonBars.new(active, open, 130.0 if layout_key().ends_with("low") else 270.0)
	bars.name = "Season"
	bars.week_wanted.connect(shell.carry_out)
	return UI.card("Weekly load, planned and done", [bars], 8)


## The open week: what it is for, then its days.
func _week(week: Dictionary) -> Control:
	var words := UI.paragraph(Format.text(week, "head_text"), "Muted")
	words.name = "AboutWeek"
	var row := UI.hbox(8)
	row.name = "Days"
	for day: Dictionary in week.days:
		var box := UI.vbox(6, [UI.label(str(day.date_text), "TinyMuted")])
		for card: Dictionary in day.cards:
			box.add_child(_card(card, str(day.date)))
		var empty := Format.text(day, "empty_text")
		if empty:
			box.add_child(UI.label(empty, "TinyMuted"))
		box.custom_minimum_size.x = 60
		row.add_child(UI.expand(box))
	return UI.vbox(10, [words, row])


## A card does here what it does in the calendar.
func _card(card: Dictionary, date: String) -> SessionCard:
	var made := SessionCard.new(card)
	if card.get("ride") != null:
		made.pressed.connect(_open_ride.bind(str(card.ride)))
	else:
		made.pressed.connect(func() -> void: PlannedPopup.open(shell, core, card, date))
	return made


func _side(plan: Dictionary, active: Dictionary) -> Control:
	var side := UI.vbox(12)
	for proposal: Dictionary in core.object("proposals").get("pending", []):
		if not proposal.get("is_about_plan", false):
			continue
		var card := ProposalPanel.new(proposal, "coach")
		card.answered.connect(func(id: String, accept: bool) -> void:
			core.act("accept" if accept else "decline", {"id": id} if accept else {"id": id, "note": ""}))
		side.add_child(card)
	side.add_child(_ask_button(str(active.name)))
	var notes := Format.text(active, "notes").strip_edges()
	if notes:
		# The core's first line of them.
		var read := UI.button("Read all", "Link", _read_rules.bind(notes), 24)
		read.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		side.add_child(UI.card("The plan's rules",
			[UI.paragraph(Format.text(active, "notes_start_text"), "SmallMuted", 1.4), read], 6))
	for one in CoreTypes.PlanState.new(plan).plans:
		if one.id == str(active.id):
			side.add_child(OfferBar.new(one.offers, core, one.id, _asking, shell.is_ready_for_commands(), _heard).quiet())
	return side


func _ask_button(plan_name: String) -> Button:
	var ask := UI.button("Ask the coach to change this plan" if plan_name else "Ask the coach for a plan", "Primary",
		func() -> void:
			if plan_name and shell.chat.draft.is_empty():
				shell.chat.draft = "About my plan “%s”: " % plan_name
			shell.go("home", {"coach": true}), 40)
	ask.set_meta("focus_key", "ask the coach")
	return ask


func _read_rules(notes: String) -> void:
	var close := UI.icon_button("×", "Close", func() -> void: shell.close_popover(), 22)
	var box := UI.vbox(12, [UI.hbox(16, [UI.expand(UI.label("The plan's rules", "Title")), close])])
	for line in notes.split("\n", false):
		box.add_child(UI.paragraph(line, "", 1.45))
	shell.open_popover(Popover.new(box, 620.0))


## An export comes back as the file's text: where it goes is the rider's choice.
func _heard(action: String, result: Dictionary) -> void:
	var answer: Variant = result.get("answer")
	if action != CoreTypes.Action.EXPORT or not result.get("ok", false) or not answer is Dictionary:
		return
	_export = str((answer as Dictionary).get("text", ""))
	if _save == null:
		_save = UI.file_dialog("Export the plan", PackedStringArray(["*.json ; Coach plans"]), write_export)
		_save.file_mode = FileDialog.FILE_MODE_SAVE_FILE
		add_child(_save, false, Node.INTERNAL_MODE_BACK)
	_save.current_file = _file_name()
	_save.popup_centered(Vector2i(800, 560))


## The core's name for the file of the plan that is followed.
func _file_name() -> String:
	var plan := core.object("plan")
	for one: Dictionary in plan.get("plans", []):
		if plan.get("active") is Dictionary and one.id == plan.active.id:
			return str(one.get("file_name", "plan.json"))
	return "plan.json"


func write_export(path: String) -> void:
	var file := FileAccess.open(path, FileAccess.WRITE)
	if not file:
		core.failed.emit("The file could not be written: %s" % error_string(FileAccess.get_open_error()))
		return
	file.store_string(_export)


func _open_ride(id: String) -> void:
	core.act("open_ride", {"id": id})
	_popover = SessionPopover.popover(core.object("review"), id)
	_popover.closed.connect(func() -> void:
		_popover = null
		core.act("close_ride"))
	shell.open_popover(_popover)
	_connect_popover()


func _sync_popover() -> void:
	if _popover:
		_popover.set_content(SessionPopover.content(core.object("review"), _popover.get_meta("ride")))
		_connect_popover()


func _connect_popover() -> void:
	var body := _popover.find_child("Session", true, false) as SessionPopover
	if not body:
		return
	body.close_wanted.connect(shell.close_popover)
	body.command_wanted.connect(shell.carry_out)
	body.upload_answered.connect(func(id: String, send: bool) -> void:
		core.act("answer_upload", {"id": id, "send": send}))
	body.coach_wanted.connect(func(title: String) -> void:
		shell.chat.draft = "About my ride “%s”: " % title
		shell.go("home", {"coach": true}))
