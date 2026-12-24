extends Screen
## The calendar, the next session and the way to the coach. A past session opens
## its popover; the coach panel takes the side column's place.

const CalendarView := preload("res://ui/screens/home/calendar_view.gd")
const SideColumn := preload("res://ui/screens/home/side_column.gd")
const CoachPanel := preload("res://ui/screens/home/coach_panel.gd")
const PlannedPopover := preload("res://ui/screens/home/planned_popover.gd")
const SessionPopover := preload("res://ui/screens/home/session_popover.gd")

const SIDE_WIDTH := 360
const COACH_WIDTH := 380

var coach_open := false
## The first day of the month shown; empty for the weeks around today.
var month := ""
var _popover: Popover


func watched() -> Array[String]:
	return ["calendar", "plan", "review", "proposals", "system"]


func layout_key() -> String:
	return ("narrow" if size.x < Tokens.NARROW else "wide") + (" compact" if _compact_calendar() else "")


func _ready() -> void:
	coach_open = args.get("coach", false)
	super()
	shell.chat.word_changed.connect(_on_word)
	_sync_popover()


func _on_changed(area: String) -> void:
	if area == "review":
		_sync_popover()
	elif area != "proposals" or not coach_open:
		super(area)


## The side column quotes the coach; an open panel says it itself.
func _on_word() -> void:
	if not coach_open:
		queue_refresh()


func compose() -> Control:
	var calendar := core.object("calendar")
	if calendar.is_empty():
		var waiting := UI.label("Waiting for the calendar…", "Muted")
		return UI.margin(waiting, 24, 24)
	var narrow := layout_key().begins_with("narrow")
	var panel: Control = null
	if coach_open:
		panel = CoachPanel.new(core, shell.chat)
		panel.closed.connect(toggle_coach.bind(false))
		if narrow:
			return UI.margin(panel, 24, 20)
	var grid := CalendarView.new(calendar, _compact_calendar())
	grid.opened.connect(open_ride)
	grid.planned_opened.connect(open_planned)
	if narrow:
		var side := SideColumn.new(core, shell.chat, true)
		_connect_side(side)
		var page := UI.vbox(20, [side, _sideways(grid)])
		var scroll := UI.scroll(UI.margin(page, 24, 20))
		scroll.set_meta("scroll_key", "page")
		return scroll
	var left := _sideways(grid)
	if coach_open:
		# The panel stays put while the calendar scrolls.
		var column := UI.scroll(left)
		column.set_meta("scroll_key", "calendar")
		panel.custom_minimum_size.x = COACH_WIDTH
		return UI.margin(UI.hbox(24, [UI.expand(column), panel]), 24, 20)
	# The calendar and the side column scroll as one page.
	var side := SideColumn.new(core, shell.chat, false)
	_connect_side(side)
	side.custom_minimum_size.x = SIDE_WIDTH
	side.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	UI.expand(left)
	var page := UI.scroll(UI.margin(UI.hbox(24, [left, side]), 24, 20, 16, 20))
	page.set_meta("scroll_key", "calendar")
	return page


## The calendar keeps its least width and scrolls sideways below it.
## Whether the calendar gets little room beside what stands next to it.
func _compact_calendar() -> bool:
	var beside := 0.0
	if size.x >= Tokens.NARROW:
		beside = 24.0 + (COACH_WIDTH if coach_open else SIDE_WIDTH)
	return size.x - 48.0 - beside < CalendarView.COMPACT_BELOW


func _sideways(grid: Control) -> ScrollContainer:
	grid.custom_minimum_size.x = Tokens.CALENDAR_MIN
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var scroll := ScrollContainer.new()
	scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.follow_focus = true
	scroll.set_meta("scroll_key", "sideways")
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(grid)
	return scroll


func _connect_side(side: Control) -> void:
	side.coach_wanted.connect(func(text: String) -> void:
		if text:
			shell.chat.draft = text
		toggle_coach(true))
	side.ride_wanted.connect(_prepare)
	side.workouts_wanted.connect(func() -> void: shell.go("workouts"))


func _prepare(choice: Variant) -> void:
	var result: Dictionary = await core.act("choose", {"ride": choice})
	if result.get("ok", false) and is_inside_tree():
		shell.go("start")


func toggle_coach(open: bool) -> void:
	coach_open = open
	refresh()


func escape() -> void:
	if coach_open:
		toggle_coach(false)


func open_ride(id: String) -> void:
	core.act("open_ride", {"id": id})
	_popover = SessionPopover.popover(core.object("review"), id)
	_popover.closed.connect(func() -> void:
		_popover = null
		core.act("close_ride"))
	shell.open_popover(_popover)
	_connect_popover()


## Fills the popover when the ride it was opened for arrives.
func _sync_popover() -> void:
	if not _popover:
		return
	var id: String = _popover.get_meta("ride")
	_popover.set_content(SessionPopover.content(core.object("review"), id))
	_connect_popover()


func _connect_popover() -> void:
	var body: Control = _popover.find_child("Session", true, false)
	if not body:
		return
	body.close_wanted.connect(shell.close_popover)
	body.publish_wanted.connect(func(id: String) -> void:
		core.act("answer_publication", {"id": id, "publish": true}))
	body.upload_answered.connect(func(id: String, send: bool) -> void:
		core.act("answer_upload", {"id": id, "send": send}))
	body.coach_wanted.connect(func(title: String) -> void:
		shell.close_popover()
		shell.chat.draft = "About my ride “%s”: " % title
		toggle_coach(true))


func open_planned(card: Dictionary, date: String) -> void:
	var body := PlannedPopover.new(card, date, str(core.object("calendar").today))
	var layer := Popover.new(body, 640.0)
	body.close_wanted.connect(shell.close_popover)
	body.ride_wanted.connect(func(session: String) -> void:
		shell.close_popover()
		_prepare({"session": session}))
	body.command_wanted.connect(func(name_: String, arguments: Dictionary) -> void:
		shell.close_popover()
		core.act(name_, arguments))
	shell.open_popover(layer)


func top_bar_extra() -> Control:
	var calendar := core.object("calendar")
	if calendar.is_empty():
		return null
	var first: String = month if month else Dates.month_start(calendar.today)
	var title := UI.label(Format.month(first), "Subtitle")
	title.custom_minimum_size.x = 140
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	title.name = "Month"
	var today := UI.button("Today", "", func() -> void: _show_month(""), 40)
	var row := UI.hbox(8, [
		UI.icon_button("‹", "Previous month", func() -> void: _show_month(Dates.month_start(first, -1))),
		title,
		UI.icon_button("›", "Next month", func() -> void: _show_month(Dates.month_start(first, 1))),
		today,
	])
	return row


func _show_month(first: String) -> void:
	month = first
	if first.is_empty():
		core.act("show_this_week")
	else:
		core.act("show_weeks", {"from": Dates.monday(first), "weeks": 6})
	shell.refresh_chrome()
