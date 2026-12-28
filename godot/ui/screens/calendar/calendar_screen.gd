extends Screen
## The calendar: a month of weeks. A card opens its pop-up, and the top bar moves
## between the months.

const CalendarView := preload("res://ui/screens/calendar/calendar_view.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")


func watched() -> Array[String]:
	return ["calendar"]


func layout_key() -> String:
	return "compact" if _compact() else "full"


## Whether the calendar gets little room.
func _compact() -> bool:
	return size.x - 48.0 < CalendarView.COMPACT_BELOW


func escape() -> void:
	shell.go("home")


func page_width() -> String:
	return "wide"


func compose() -> Control:
	var calendar := core.object("calendar")
	if calendar.is_empty():
		return UI.margin(UI.label("Waiting for the calendar…", "Muted"), 24, 24)
	var drag := DragMove.new(shell)
	var grid := CalendarView.new(calendar, _compact(), drag)
	grid.opened.connect(func(id: String) -> void: RidePopup.open(shell, core, id))
	grid.planned_opened.connect(func(card: Dictionary, date: String) -> void:
		PlannedPopup.open(shell, core, card, date))
	var page := UI.scroll(UI.margin(_sideways(grid, drag.over(grid)), 24, 20, 24, 16))
	page.set_meta("scroll_key", "calendar")
	return page


## The calendar keeps its least width and scrolls sideways below it.
func _sideways(grid: Control, content: Control) -> ScrollContainer:
	grid.custom_minimum_size.x = Tokens.CALENDAR_MIN
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var scroll := ScrollContainer.new()
	scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	scroll.follow_focus = true
	scroll.set_meta("scroll_key", "sideways")
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(content)
	return scroll


func top_bar_extra() -> Control:
	var calendar := core.object("calendar")
	if calendar.is_empty():
		return null
	var title := UI.label(str(calendar.month), "Subtitle")
	title.custom_minimum_size.x = 140
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	title.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	title.name = "Month"
	var today := UI.button("Today", "", func() -> void: core.act("show_this_week"), Tokens.BAR_BUTTON)
	var before := UI.icon_button("‹", "Previous month",
		func() -> void: core.act("show_month", {"of": calendar.month_before}))
	var after := UI.icon_button("›", "Next month",
		func() -> void: core.act("show_month", {"of": calendar.month_after}))
	for arrow: Button in [before, after]:
		arrow.custom_minimum_size.y = Tokens.BAR_BUTTON
	return UI.hbox(8, [before, title, after, today])
