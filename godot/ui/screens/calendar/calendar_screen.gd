extends Screen
## The calendar: a month of weeks, headed by the controls that move between the
## months and the month's name. A card opens its pop-up.

const CalendarView := preload("res://ui/screens/calendar/calendar_view.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")


var _grid: CalendarView
var _file_dialog: FileDialog


func watched() -> Array[String]:
	return ["calendar", "fitness"]


## The marks follow the sync without the page being made anew.
func _ready() -> void:
	super()
	core.changed.connect(_on_sync)
	shell.imports.changed.connect(queue_refresh)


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


## The computer's own file dialog, for whatever can be imported.
func ask_for_file() -> void:
	if _file_dialog == null:
		_file_dialog = UI.files_dialog("Import files", PackedStringArray(ImportRun.FILTERS),
			func(paths: PackedStringArray) -> void: shell.imports.start(core, paths))
		# Internal, so that a rebuild of the screen leaves it open.
		add_child(_file_dialog, false, Node.INTERNAL_MODE_BACK)
	_file_dialog.popup_centered(Vector2i(800, 560))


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
	var month := UI.vbox(8, [_heading(calendar, grid)])
	if Format.text(calendar, "empty_text"):
		month.add_child(_ways(Format.text(calendar, "empty_text")))
	month.add_child(_sideways(grid, drag.over(grid)))
	var page := UI.scroll(UI.margin(month, 24, 20, 24, 16))
	page.set_meta("scroll_key", "calendar")
	return page


## The one line of an empty calendar, with the ways it names.
func _ways(words: String) -> Control:
	var plans := UI.button("Plans", "Link", func() -> void: shell.go("plans"), 24)
	var home := UI.button("Home", "Link", func() -> void: shell.go("home"), 24)
	var line := UI.hbox(12, [UI.label(words, "Muted"), plans, home])
	line.name = "Empty"
	return line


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


## Today's fitness and form in a line, which opens the full chart; null with
## nothing to tell.
func _fitness_line() -> Control:
	var state := CoreTypes.fitness(core)
	var line: CoreTypes.FitnessLine = null if state == null else state.line
	if line == null:
		return null
	var zone := UI.label(line.zone_name, "Muted")
	zone.add_theme_color_override("font_color", Tokens.c(line.colour))
	var arrow := UI.label("›", "Muted")
	var words := UI.hbox(6, [UI.label(line.text, "Muted"), zone, arrow])
	words.alignment = BoxContainer.ALIGNMENT_CENTER
	var press := Pressable.new(words, 6, 0)
	press.name = "Fitness line"
	press.tooltip_text = line.hint
	press.custom_minimum_size.y = Tokens.BAR_BUTTON
	press.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	press.set_meta("focus_key", "calendar fitness")
	press.pressed.connect(shell.open_fitness)
	return press


## The arrows with "Today" between them, then the month's name and the fitness
## line. The buttons come first, so that they stay put whatever the name's
## length. "Import…" ends where Sunday's column does, before the weeks' totals.
func _heading(calendar: Dictionary, grid: CalendarView) -> Control:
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
	var bring := UI.button("Import…", "", ask_for_file, Tokens.BAR_BUTTON)
	bring.name = "Import"
	bring.set_meta("focus_key", "calendar import")
	bring.disabled = not shell.is_ready_for_commands() or shell.imports.is_running()
	var end := ShortOfTheEnd.new(bring)
	# Short of the grid's end by what the columns came to there, so never more
	# than the totals are wide.
	var totals := grid.week_heading()
	totals.item_rect_changed.connect(func() -> void:
		var gap := grid.column_gap()
		end.short = clampf(grid.size.x - totals.position.x + gap, gap, totals.size.x + gap + 8))
	# A narrow window has no room for the line or the button beside the month:
	# they go under.
	var left := UI.hbox(10, [UI.hbox(4, [before, today, after]), title])
	var row := UI.flow(10, [left])
	var line := _fitness_line()
	if line:
		row.add_child(line)
	row.add_child(UI.expand(end))
	return row


## A button at the right end of the room it is given, stopping `short` of it
## where there is room to. It asks for the button's width alone, so that it
## never widens the page.
class ShortOfTheEnd:
	extends Container

	var short := 0.0:
		set(value):
			if value != short:
				short = value
				queue_sort()
	var _button: Button

	func _init(button: Button) -> void:
		_button = button
		add_child(button)

	func _get_minimum_size() -> Vector2:
		return _button.get_combined_minimum_size()

	func _notification(what: int) -> void:
		if what == NOTIFICATION_SORT_CHILDREN:
			var wanted := _button.get_combined_minimum_size()
			fit_child_in_rect(_button, Rect2(Vector2(maxf(0.0, size.x - wanted.x - short),
				roundf((size.y - wanted.y) / 2.0)), wanted))
