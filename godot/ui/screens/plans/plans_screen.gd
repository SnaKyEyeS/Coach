extends Screen
## The list of plans: the followed ones first (the core's order), each with its
## figures, the shape of its weeks and where it stands, and behind its "…" what
## can be done with it. A plan is made with the coach.

const SIGN_SIZE := 18
const NewPlan := preload("res://ui/screens/plan_grid/new_plan.gd")
## The widths of a row's columns.
const DOT := 14
const WEEKS := 76
const HOURS := 150
const SHAPE := 119
const STATE := 172

var _actions: PlanActions
var _file_dialog: FileDialog


func watched() -> Array[String]:
	return ["plan", "system"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func _ready() -> void:
	_actions = PlanActions.new(core, shell)
	add_child(_actions, false, Node.INTERNAL_MODE_BACK)
	shell.imports.changed.connect(queue_refresh)
	super()


## What was said of an import is said until the rider leaves.
func _exit_tree() -> void:
	shell.imports.forget()


func page_width() -> String:
	return "wide"


func compose() -> Control:
	var ask := UI.button("Ask the coach for a plan", "Primary",
		func() -> void: shell.ask_coach(), Tokens.BAR_BUTTON)
	ask.name = "AskForPlan"
	ask.set_meta("focus_key", "ask for a plan")
	var system := core.object("system")
	UI.asks_coach(ask, system)
	var bring := UI.button("Import…", "", ask_for_file, Tokens.BAR_BUTTON)
	bring.name = "Import"
	bring.set_meta("focus_key", "import")
	bring.disabled = not shell.is_ready_for_commands() or shell.imports.is_running()
	var make := UI.button("New plan", "", ask_for_new, Tokens.BAR_BUTTON)
	make.name = "NewPlan"
	make.set_meta("focus_key", "new plan")
	make.disabled = not shell.is_ready_for_commands()
	# Without Claude Code what works leads.
	var ways: Array = [ask, make, bring]
	if UI.has_no_claude(system):
		make.theme_type_variation = "Primary"
		ways = [make, bring, ask]
	var column := UI.vbox(8, [UI.page_heading([UI.label("Plans", "H1")], ways)])
	var report := shell.imports.report()
	if report:
		column.add_child(report)
	var state := CoreTypes.plan(core)
	if not state:
		column.add_child(UI.label("Reading the plans…", "Muted"))
	elif state.plans.is_empty():
		var about := UI.paragraph(Format.text(core.object("plan"), "empty_text"), "Muted", 1.45)
		about.name = "NoPlan"
		column.add_child(about)
	else:
		var first: Control = null
		for plan: Dictionary in core.object("plan").plans:
			var row := _row(plan)
			column.add_child(row)
			if not first:
				first = row.find_child("Open", true, false) as Control
		_take_keyboard.call_deferred(first)
	var page := UI.scroll(UI.margin(column, 24, 16))
	page.set_meta("scroll_key", "plans")
	return page


## So that the arrows and Enter work at once, unless something has the keyboard
## already.
func _take_keyboard(row: Control) -> void:
	if is_instance_valid(row) and row.is_inside_tree() and get_viewport().gui_get_focus_owner() == null \
			and shell.popover == null:
		row.grab_focus(true)


func _row(plan: Dictionary) -> Control:
	var followed: bool = plan.is_followed
	var wide := layout_key() == "wide"
	var dot := UI.label("●" if followed else "", "Accent")
	dot.custom_minimum_size.x = DOT
	var name_label := UI.label(str(plan.name), "Subtitle")
	name_label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var words := UI.vbox(2, [name_label])
	var goal := Format.text(plan, "goal_text")
	if goal:
		var line := UI.label(goal, "SmallMuted")
		line.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		words.add_child(line)
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var line_of := UI.hbox(12, [dot, UI.expand(words), _column(UI.label(str(plan.weeks_text), "SmallMuted"), WEEKS)])
	if wide:
		line_of.add_child(_column(UI.label(Format.text(plan, "hours_text"), "SmallMuted"), HOURS))
		line_of.add_child(_column(Shape.new(plan.shape, plan.progress), SHAPE))
	var stands := UI.vbox(3, [UI.label(str(plan.state_text), "Accent" if followed else "SmallMuted")])
	if plan.progress != null:
		var bar := Share.new(float(plan.progress.share))
		stands.add_child(bar)
	line_of.add_child(_column(stands, STATE))
	line_of.custom_minimum_size.y = 46
	var open := Pressable.new(line_of, 6, 0)
	open.name = "Open"
	open.set_meta("focus_key", "plan " + str(plan.id))
	open.pressed.connect(func() -> void: _open(plan))
	var more := UI.button("…", "Quiet", Callable(), Tokens.BAR_BUTTON)
	more.name = "More"
	more.tooltip_text = "What can be done with %s" % plan.name
	more.set_meta("focus_key", "more " + str(plan.id))
	more.pressed.connect(func() -> void: _actions.menu(more, plan))
	more.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var box := UI.panel("PlanBoxFollowed" if followed else "PlanBox", UI.hbox(8, [UI.expand(open), more]))
	box.name = "Plan " + str(plan.id)
	return box


func _column(control: Control, wide: int) -> Control:
	control.custom_minimum_size.x = wide
	control.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return control


func _open(plan: Dictionary) -> void:
	for offer: Dictionary in plan.offers:
		if offer.action == CoreTypes.Action.OPEN:
			_actions.press(CoreTypes.Offer.new(offer), plan)


## The few things a plan made by hand is asked for; its grid opens then.
func ask_for_new() -> void:
	var dialog := NewPlan.new(core)
	dialog.done.connect(shell.close_popover)
	dialog.made.connect(func(id: String) -> void: shell.go("plan_grid", {"open": id}))
	shell.open_popover(Popover.new(dialog, NewPlan.WIDTH))


func ask_for_file() -> void:
	if _file_dialog == null:
		_file_dialog = UI.files_dialog("Import files", PackedStringArray(ImportRun.FILTERS), import_files)
		# Internal, so that a rebuild of the screen leaves it open.
		add_child(_file_dialog, false, Node.INTERNAL_MODE_BACK)
	_file_dialog.popup_centered(Vector2i(800, 560))


func import_files(paths: PackedStringArray) -> void:
	shell.imports.start(core, paths)


## The loads of a plan's weeks as small bars, on a line as long as the longest
## plans; the weeks behind the rider are filled.
class Shape extends Control:
	## A shorter plan's bars stand at the left of this many places.
	const PLACES := 17
	const HIGH := 30.0

	var _weeks: Array
	var _behind := 0

	func _init(weeks: Array, progress: Variant) -> void:
		_weeks = weeks
		_behind = 0 if progress == null else int(progress.week) - 1
		custom_minimum_size.y = HIGH
		resized.connect(queue_redraw)

	func _draw() -> void:
		var step := size.x / maxi(_weeks.size(), PLACES)
		var base := size.y - 1.0
		draw_rect(Rect2(0, base, size.x, 1), Tokens.c("line_strong"))
		for i in _weeks.size():
			var high := float(_weeks[i]) * (size.y - 2.0)
			var ink := Tokens.c("accent") if i < _behind else Color(Tokens.c("accent"), 0.35)
			draw_rect(Rect2(i * step, base - high, maxf(step - 1.0, 1.0), high), ink)


## How far the rider is, as a thin line.
class Share extends Control:
	var _share := 0.0

	func _init(share: float) -> void:
		_share = clampf(share, 0.0, 1.0)
		custom_minimum_size.y = 3
		resized.connect(queue_redraw)

	func _draw() -> void:
		draw_rect(Rect2(Vector2.ZERO, size), Tokens.c("line_strong"))
		draw_rect(Rect2(0, 0, size.x * _share, size.y), Tokens.c("accent"))
