extends Screen
## The calendar: a month of weeks, headed by the controls that move between the
## months and the month's name. A card opens its pop-up.

const CalendarView := preload("res://ui/screens/calendar/calendar_view.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")


var _grid: CalendarView


func watched() -> Array[String]:
	return ["calendar"]


## The marks follow the sync without the page being made anew.
func _ready() -> void:
	super()
	core.changed.connect(_on_sync)


func _on_sync(area: String) -> void:
	if area == "sync" and is_instance_valid(_grid):
		_grid.mark(core.object("sync").get("differences", []))


func layout_key() -> String:
	return "compact" if _compact() else "full"


## Whether the calendar gets little room.
func _compact() -> bool:
	return size.x - 48.0 < CalendarView.COMPACT_BELOW


func page_width() -> String:
	return "wide"


func compose() -> Control:
	var calendar := core.object("calendar")
	if calendar.is_empty():
		return UI.margin(UI.label("Waiting for the calendar…", "Muted"), 24, 24)
	var drag := DragMove.new(shell)
	var grid := CalendarView.new(calendar, _compact(), drag)
	grid.opened.connect(func(id: String) -> void: RidePopup.open(shell, core, id))
	grid.planned_opened.connect(func(card: Dictionary, _date: String) -> void:
		PlannedPopup.open(shell, card))
	grid.difference_wanted.connect(shell.open_differences)
	grid.mark(core.object("sync").get("differences", []))
	_grid = grid
	var month := UI.vbox(8, [_heading(calendar), _sideways(grid, drag.over(grid))])
	var page := UI.scroll(UI.margin(month, 24, 20, 24, 16))
	page.set_meta("scroll_key", "calendar")
	return page


## The calendar keeps its least width and scrolls sideways below it.
func _sideways(grid: Control, content: Control) -> ScrollContainer:
	grid.custom_minimum_size.x = Tokens.CALENDAR_MIN
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var scroll := ScrollContainer.new()
	scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.set_meta("scroll_key", "sideways")
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(content)
	ShownRings.on(scroll)
	return scroll


## The arrows with "Today" between them, then the month's name. The buttons come
## first, so that they stay put whatever the name's length.
func _heading(calendar: Dictionary) -> Control:
	var title := UI.label(str(calendar.month), "H2")
	title.name = "Month"
	var before := UI.icon_button("‹", "Previous month",
		func() -> void: core.act("show_month", {"of": calendar.month_before}))
	var after := UI.icon_button("›", "Next month",
		func() -> void: core.act("show_month", {"of": calendar.month_after}))
	var today := UI.button("Today", "", func() -> void: core.act("show_this_week"), Tokens.BAR_BUTTON)
	for button: Button in [before, today, after]:
		button.custom_minimum_size.y = Tokens.BAR_BUTTON
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.page_heading([UI.hbox(4, [before, today, after]), title], [])
