extends VBoxContainer
## The library's workouts as slim rows under the headings of the Workouts page,
## with a field to search them. In the grid's strip a row is dragged onto a day
## (`drags`); in a pop-up it is pressed.

## A row was pressed.
signal chosen(id: String)
## What is typed into the search field.
signal searched(text: String)

var _workouts: Array
var _drags := false
var _rows := UI.vbox(4)
var scroll: ScrollContainer


## `workouts` are the library's cards as the core has them.
func _init(workouts: Array, drags: bool, text := "") -> void:
	_workouts = workouts
	_drags = drags
	add_theme_constant_override("separation", 6)
	var field := LineEdit.new()
	field.name = "Search"
	field.placeholder_text = "Search workouts"
	field.text = text
	field.custom_minimum_size.y = Tokens.BAR_BUTTON
	field.set_meta("focus_key", "search workouts")
	field.text_changed.connect(func(typed: String) -> void:
		searched.emit(typed)
		_fill(typed))
	# Enter takes the first that was found.
	field.text_submitted.connect(func(_typed: String) -> void:
		for row in _rows.get_children():
			if row is Pressable:
				(row as Pressable).pressed.emit()
				return)
	add_child(field)
	scroll = UI.scroll(_rows)
	scroll.set_meta("scroll_key", "workout strip" if drags else "workout choice")
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_child(scroll)
	_fill(text)


func _fill(text: String) -> void:
	UI.clear(_rows)
	var wanted := text.strip_edges().to_lower()
	var heading := ""
	for workout: Dictionary in _workouts:
		var words: Array = [workout.name, workout.code if workout.code != null else ""] + workout.tags
		if wanted and not words.any(func(word: String) -> bool: return word.to_lower().contains(wanted)):
			continue
		if workout.group_text != heading:
			heading = workout.group_text
			var title := UI.label(heading, "SmallMuted")
			title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
			title.add_theme_font_override("font", Fonts.face("medium"))
			_rows.add_child(title)
		_rows.add_child(Row.new(workout, _drags, func() -> void: chosen.emit(str(workout.id))))


## The shape, the name and the length of a workout.
static func face(workout: Dictionary) -> Control:
	var shape := ProfileView.new(workout.preview.blocks, 22, 1.0, 1.0)
	shape.custom_minimum_size.x = 38
	shape.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var name_label := UI.label(str(workout.name), "Small")
	name_label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var words := UI.vbox(0, [name_label, UI.label(str(workout.preview.duration.text), "TinyMuted")])
	return UI.hbox(8, [shape, UI.expand(words)])


class Row extends Pressable:
	var id: String
	var _workout: Dictionary
	var _drags := false

	func _init(workout: Dictionary, drags: bool, press: Callable) -> void:
		super(preload("res://ui/screens/plan_grid/workout_list.gd").face(workout), 8, 3)
		_workout = workout
		_drags = drags
		id = str(workout.id)
		name = "Workout " + id
		tooltip_text = str(workout.name)
		accessibility_name = str(workout.name)
		set_meta("focus_key", "choose " + id)
		if drags:
			# It is taken with the pointer; by the keyboard a day's "+" offers it.
			focus_mode = Control.FOCUS_NONE
			mouse_default_cursor_shape = Control.CURSOR_DRAG
		else:
			pressed.connect(press)

	func _draw() -> void:
		Draw.rounded(self, Rect2(Vector2.ZERO, size), Tokens.c("card"), 8, Tokens.c("line"))
		super()

	func _get_drag_data(_at: Vector2) -> Variant:
		if not _drags:
			return null
		var held := PanelContainer.new()
		held.theme_type_variation = "Menu"
		held.add_child(preload("res://ui/screens/plan_grid/workout_list.gd").face(_workout))
		held.custom_minimum_size.x = 170
		set_drag_preview(held)
		return {"workout": id}
