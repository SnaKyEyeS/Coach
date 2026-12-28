extends Screen
## A plan as a grid, to be edited and made by hand: weeks as rows, their seven
## days, and at its right the library's workouts to drag onto them. Every change
## is kept as it is made, and the last can be undone. All of it is the core's
## `plan_grid`; `args.open` is the plan.

const DayCell := preload("res://ui/screens/plan_grid/day_cell.gd")
const WeekBars := preload("res://ui/screens/plan_grid/week_bars.gd")
const WorkoutList := preload("res://ui/screens/plan_grid/workout_list.gd")
const Popups := preload("res://ui/screens/plan_grid/grid_popups.gd")

const PHASE_WIDE := 84
const NUMBER_WIDE := 26
const SUM_WIDE := 62
const MENU_WIDE := 28
const STRIP_WIDE := 216
const GAP := 6
## This near the edge of the rows a drag moves them, this far a frame.
const EDGE := 28.0
const PACE := 8

var _actions: PlanActions
## The strip is put away; what is searched for in it.
var _folded := false
var _search := ""
## The first and last week that are being named; 0 for none.
var _naming := Vector2i.ZERO
## A grid has been shown: if there is none any more, the plan is gone.
var _had := false
var _scroll: ScrollContainer
var _hint: PanelContainer
var _hint_text: Label


func watched() -> Array[String]:
	return ["plan_grid", "library"]


func _ready() -> void:
	_actions = PlanActions.new(core, shell)
	add_child(_actions, false, Node.INTERNAL_MODE_BACK)
	_hint_text = UI.label("", "Small")
	_hint = PanelContainer.new()
	_hint.theme_type_variation = "Menu"
	_hint.name = "Hint"
	_hint.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_hint.add_child(_hint_text)
	_hint.top_level = true
	_hint.visible = false
	add_child(_hint, false, Node.INTERNAL_MODE_BACK)
	super()
	set_process(false)
	_open()


func _exit_tree() -> void:
	core.act("close_plan_grid")


## A plan that cannot be opened leaves the list to choose from.
func _open() -> void:
	var result: Dictionary = await core.send({"open_plan_grid": {"id": str(args.get("open", ""))}})
	if not result.get("ok", false) and is_inside_tree():
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", "The plan cannot be opened.")))
		shell.go("plans")


func escape() -> void:
	_done()


## Back to the week view; what was changed is kept already.
func _done() -> void:
	shell.go("plan", {"open": {"open_plan": {"id": str(args.get("open", ""))}}})


func _grid() -> Variant:
	var grid: Variant = core.object("plan_grid").get("grid")
	return grid if grid is Dictionary and str(grid.id) == str(args.get("open", "")) else null


func page_width() -> String:
	return "wide"


func compose() -> Control:
	_scroll = null
	var grid: Variant = _grid()
	if grid == null:
		if _had:
			# It was deleted.
			shell.go.call_deferred("plans")
		return UI.margin(UI.label("Reading the plan…", "Muted"), 24, 16)
	_had = true
	var body := UI.hbox(10, [UI.expand(_table(grid))])
	if not _folded:
		body.add_child(_strip())
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	return UI.margin(UI.vbox(6, [_head(grid), body]), 24, 8, 16, 4)


func _head(grid: Dictionary) -> Control:
	var back := UI.button("‹ Plans", "Quiet", func() -> void: shell.go("plans"), Tokens.BAR_BUTTON)
	back.set_meta("focus_key", "back")
	var field := TextField.new("", str(grid.name), "plan name")
	(field.get_child(0) as CanvasItem).visible = false
	field.name = "Name"
	field.edit.add_theme_font_override("font", Fonts.face("medium"))
	field.edit.add_theme_font_size_override("font_size", Tokens.size("lead"))
	field.edit.custom_minimum_size = Vector2(clampf(Draw.width(str(grid.name), Tokens.size("lead"),
		"medium") + 28.0, 160.0, 300.0), Tokens.BAR_BUTTON)
	field.committed.connect(func(text: String) -> void: _change({"rename": text}))
	field.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var more := UI.button("…", "Quiet", Callable(), Tokens.BAR_BUTTON)
	more.name = "More"
	more.tooltip_text = "What can be done with this plan"
	more.set_meta("focus_key", "plan menu")
	# The name has its field here.
	var menu_of := grid.duplicate()
	menu_of.offers = grid.offers.filter(func(offer: Dictionary) -> bool:
		return offer.action != CoreTypes.Action.RENAME)
	more.pressed.connect(func() -> void: _actions.menu(more, menu_of))
	var line := UI.hbox(10, [back, field, more, UI.expand(_said(grid))])
	var ask := UI.button("Ask the coach to change this plan", "", func() -> void:
		if shell.chat.draft.is_empty():
			shell.chat.draft = "About my plan “%s”: " % grid.name
		shell.go("home", {"coach": true}), Tokens.BAR_BUTTON)
	ask.name = "Ask"
	ask.set_meta("focus_key", "ask the coach")
	line.add_child(ask)
	var done := UI.button("Done", "Primary", _done, Tokens.BAR_BUTTON)
	done.name = "Done"
	done.custom_minimum_size.x = 96
	line.add_child(done)
	return line


## The facts of the plan, or the last change with the way to take it back.
func _said(grid: Dictionary) -> Control:
	var last: Variant = grid.last_change
	var words := UI.label(str(grid.facts_text) if last == null else str(last.text), "SmallMuted")
	words.name = "Said"
	words.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	words.tooltip_text = words.text
	words.mouse_filter = Control.MOUSE_FILTER_PASS
	if last == null:
		return words
	words.custom_minimum_size.x = minf(Draw.width(words.text, Tokens.size("small")) + 2.0, 320.0)
	var offer: Dictionary = last.offer
	var button := UI.button(str(offer.label), "Link", func() -> void: shell.carry_out(offer.command),
		Tokens.BAR_BUTTON)
	button.name = "Undo"
	button.tooltip_text = "Ctrl+Z"
	return UI.hbox(6, [words, button])


func _unhandled_key_input(event: InputEvent) -> void:
	var key := event as InputEventKey
	var grid: Variant = _grid()
	if key and key.pressed and not key.echo and key.keycode == KEY_Z and key.is_command_or_control_pressed() \
			and shell.popover == null and grid != null and grid.last_change != null:
		get_viewport().set_input_as_handled()
		shell.carry_out(grid.last_change.offer.command)


## One line of the grid: what is left of the days, the seven of them, and what
## is right of them.
func _line(phase: Control, number: Control, days: Array, sum: Control, menu: Control) -> HBoxContainer:
	var row := UI.hbox(GAP)
	for pair: Array in [[phase, PHASE_WIDE], [number, NUMBER_WIDE]]:
		var control: Control = pair[0]
		control.custom_minimum_size.x = pair[1]
		row.add_child(control)
	for day: Control in days:
		day.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(day)
	sum.custom_minimum_size.x = SUM_WIDE
	row.add_child(sum)
	menu.custom_minimum_size.x = MENU_WIDE
	row.add_child(menu)
	return row


func _table(grid: Dictionary) -> Control:
	var weeks: Array = grid.weeks
	var bars := WeekBars.new(weeks, float(grid.highest_load))
	bars.name = "Bars"
	var left := PHASE_WIDE + NUMBER_WIDE + 2 * GAP
	var right := SUM_WIDE + MENU_WIDE + 2 * GAP
	var top := UI.hbox(0, [UI.margin(Control.new(), 0, 0, left, 0), UI.expand(bars)])
	if _folded:
		var unfold := UI.button("Workouts ›", "Link", func() -> void: _fold(false), Tokens.BAR_BUTTON)
		unfold.name = "Unfold"
		unfold.custom_minimum_size.x = right
		unfold.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		top.add_child(unfold)
	else:
		top.add_child(UI.margin(Control.new(), 0, 0, right, 0))
	var names: Array = weeks[0].days.map(func(day: Dictionary) -> Control:
		var label := UI.label(str(day.weekday_text), "TinyMuted")
		label.clip_text = true
		return label)
	var head := _line(UI.label("Week", "TinyMuted"), Control.new(), names,
		UI.label("Hours · load", "TinyMuted"), Control.new())
	var rows := UI.vbox(0)
	rows.name = "Rows"
	for week: Dictionary in weeks:
		rows.add_child(UI.rule())
		rows.add_child(_row(grid, week))
	_scroll = UI.scroll(rows)
	_scroll.name = "Scroll"
	_scroll.set_meta("scroll_key", "plan grid")
	# The room of its bar is kept, so that the columns stand under their names.
	_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var over := MarginContainer.new()
	over.add_child(UI.vbox(7, [top, head]))
	var bar := _scroll.get_v_scroll_bar()
	over.ready.connect(func() -> void:
		over.add_theme_constant_override("margin_right", int(bar.get_combined_minimum_size().x)))
	return UI.vbox(2, [over, _scroll])


func _row(grid: Dictionary, week: Dictionary) -> Control:
	var number: int = int(week.week)
	var phase: Variant = week.phase
	var mark := ColorRect.new()
	mark.custom_minimum_size.x = 3
	mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
	mark.color = Color.TRANSPARENT if phase == null \
		else Tokens.c("accent" if int(phase.index) % 2 == 0 else "line_strong")
	var named := UI.vbox(0)
	if phase != null and (int(phase.first_week) == number):
		var phase_name := UI.label(str(phase.name), "Small")
		phase_name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		phase_name.tooltip_text = str(phase.name)
		phase_name.mouse_filter = Control.MOUSE_FILTER_PASS
		named.add_child(phase_name)
		named.add_child(UI.label(str(phase.weeks_text), "TinyMuted"))
	var at := UI.button(str(number), "Quiet", func() -> void: _name_phase(number), Tokens.BAR_BUTTON)
	at.name = "Number"
	at.set_meta("focus_key", "week %d" % number)
	at.tooltip_text = "Name a phase from %s" % week.label
	at.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	if week.is_current:
		at.add_theme_color_override("font_color", Tokens.c("accent"))
	var days: Array = week.days.map(func(day: Dictionary) -> Control:
		var cell := DayCell.new(number, day)
		cell.add_wanted.connect(func() -> void: _add(number, day))
		cell.session_pressed.connect(func(tile: DayCell.Tile) -> void: _session_menu(tile, number, day))
		cell.dropped.connect(func(data: Dictionary) -> void: _drop(number, day, data))
		return cell)
	# A week with nothing to ride has no total.
	var hours := Format.text(week, "hours_text")
	var sum := UI.vbox(0)
	if hours:
		sum.add_child(UI.label(hours, "Small"))
		sum.add_child(UI.label("load %s" % week.load_text, "TinyMuted"))
	sum.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var more := UI.button("…", "Quiet", Callable(), Tokens.BAR_BUTTON)
	more.name = "WeekMore"
	more.set_meta("focus_key", "week menu %d" % number)
	more.tooltip_text = "What can be done with %s" % week.label
	more.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	more.pressed.connect(func() -> void: _week_menu(more, grid, number))
	var row := _line(UI.hbox(5, [mark, UI.expand(named)]), at, days, sum, more)
	var box := PanelContainer.new()
	box.name = "Week %d" % number
	var wash := number >= _naming.x and number <= _naming.y
	box.add_theme_stylebox_override("panel", ThemeBuilder.pad(ThemeBuilder.box(
		Color(Tokens.c("accent"), 0.12) if wash else Color.TRANSPARENT, Color.TRANSPARENT, 6), 0, 3))
	box.add_child(row)
	return box


func _strip() -> Control:
	var hide := UI.button("Hide ›", "Link", func() -> void: _fold(true), 24)
	hide.name = "Fold"
	var list := WorkoutList.new(core.object("library").get("workouts", []), true, _search)
	list.name = "Workouts"
	list.searched.connect(func(text: String) -> void: _search = text)
	list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var panel := UI.panel("Row", UI.vbox(6, [UI.hbox(8, [UI.expand(UI.caps("Workouts")), hide]), list]))
	panel.name = "Strip"
	panel.custom_minimum_size.x = STRIP_WIDE
	return panel


func _fold(away: bool) -> void:
	_folded = away
	queue_refresh()


func _change(change: Variant) -> void:
	shell.carry_out({"edit_plan": {"id": str(args.open), "change": change}})


func _drop(week: int, day: Dictionary, data: Dictionary) -> void:
	if data.has("workout"):
		_change({"add": {"week": week, "weekday": day.weekday, "session": {"workout": data.workout}}})
	else:
		_change({"move": {"session": data.session, "week": week, "weekday": day.weekday}})


func _add(week: int, day: Dictionary) -> void:
	shell.open_popover(Popover.new(Popups.Add.new(shell, str(args.open), week, day), Popups.WIDTH))


func _session_menu(tile: DayCell.Tile, week: int, day: Dictionary) -> void:
	var session: Dictionary = tile.session
	var box := UI.vbox(2)
	box.name = "SessionMenu"
	var plan := str(args.open)
	var refused: Variant = session.refused_text
	_entry(box, "Change workout", refused, func() -> void:
		shell.open_popover(Popover.new(Popups.Change.new(shell, plan, session), Popups.WIDTH)))
	_entry(box, "Move to…", refused, func() -> void:
		shell.open_popover(Popover.new(Popups.Move.new(shell, plan, session, _grid().weeks, week,
			str(day.weekday)), Popups.WIDTH)))
	if day.accepts:
		_entry(box, "Add another here", null, _add.bind(week, day))
	box.add_child(UI.rule())
	var offer := CoreTypes.Offer.new(session.remove)
	_entry(box, offer.label, offer.refused_text, func() -> void: _actions.press(offer, {})).name = "Remove"
	shell.open_menu(box, tile.get_global_rect().end, PlanActions.MENU_WIDTH)


func _week_menu(button: Button, grid: Dictionary, week: int) -> void:
	var box := UI.vbox(2)
	box.name = "WeekMenu"
	_entry(box, "Name a phase…", null, _name_phase.bind(week))
	var offers := [grid.add_week]
	if week == grid.weeks.size():
		offers.append(grid.remove_week)
	for one: Dictionary in offers:
		var offer := CoreTypes.Offer.new(one)
		_entry(box, offer.label, offer.refused_text, func() -> void: _actions.press(offer, {}))
	shell.open_menu(box, button.get_global_rect().end, PlanActions.MENU_WIDTH)


func _entry(box: Control, label: String, refused: Variant, press: Callable) -> Button:
	var entry := UI.button(label, "Entry", func() -> void:
		shell.close_popover()
		press.call(), Tokens.BAR_BUTTON)
	entry.alignment = HORIZONTAL_ALIGNMENT_LEFT
	entry.disabled = refused != null or not shell.is_ready_for_commands()
	entry.tooltip_text = "" if refused == null else str(refused)
	box.add_child(entry)
	return entry


func _name_phase(first: int) -> void:
	var content := Popups.Phase.new(shell, str(args.open), _grid().weeks, first)
	var phase: Variant = _grid().weeks[first - 1].phase
	_wash(first, first if phase == null else int(phase.last_week))
	content.reaches.connect(func(last: int) -> void: _wash(first, last))
	var layer := Popover.new(content, Popups.WIDTH)
	layer.closed.connect(func() -> void: _wash(0, 0))
	shell.open_popover(layer)


func _wash(first: int, last: int) -> void:
	_naming = Vector2i(first, last)
	queue_refresh()


func _notification(what: int) -> void:
	if what == NOTIFICATION_DRAG_BEGIN:
		set_process(true)
	elif what == NOTIFICATION_DRAG_END and _hint != null:
		set_process(false)
		_hold(null, "")


## While something is carried: the day under it is marked and says what the drop
## would do, and the rows move when it is held at their edge.
func _process(_delta: float) -> void:
	if not get_viewport().gui_is_dragging() or _scroll == null:
		return
	var data: Variant = get_viewport().gui_get_drag_data()
	var at := get_global_mouse_position()
	var area := _scroll.get_global_rect()
	if at.x >= area.position.x and at.x <= area.end.x:
		if at.y > area.end.y - EDGE and at.y < area.end.y + EDGE:
			_scroll.scroll_vertical += PACE
		elif at.y < area.position.y + EDGE and at.y > area.position.y - EDGE:
			_scroll.scroll_vertical -= PACE
	var over: DayCell = null
	if area.has_point(at):
		for cell: Node in _scroll.find_children("Day *", "Control", true, false):
			if (cell as Control).get_global_rect().has_point(at) and (cell as DayCell).takes(data):
				over = cell
				break
	var said := ""
	if over != null:
		said = str(over.day.add_text if (data as Dictionary).has("workout") else over.day.move_text)
	_hold(over, said)


func _hold(over: DayCell, said: String) -> void:
	for cell: Node in find_children("Day *", "Control", true, false):
		(cell as DayCell).held = cell == over
	_hint.visible = over != null
	if over != null:
		_hint_text.text = said
		_hint.reset_size()
		var wide := _hint.get_combined_minimum_size()
		_hint.global_position = Vector2(over.get_global_rect().get_center().x - wide.x / 2.0,
			over.global_position.y - wide.y - 2.0).round()
