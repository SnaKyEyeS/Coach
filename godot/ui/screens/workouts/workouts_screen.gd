extends Screen
## The library in its plain form: every workout with what it amounts to, under
## its group (a plan, the rider's own, the starters), and "Ride" on each. The arrows move from one "Ride"
## to the next and Enter takes it.

## The widest the list gets (design pixels).
const WIDTH := 900
## The command for an empty workout: nothing of the core offers it.
const NEW := {"open_workout_editor": {"of": "new"}}
## Below this width the profile gives its room to the name.
const NARROW := 700

var file_dialog: FileDialog


func watched() -> Array[String]:
	return ["library"]


func layout_key() -> String:
	return "narrow" if size.x < NARROW else "wide"


func _ready() -> void:
	shell.imports.changed.connect(queue_refresh)
	super()


## What was said of an import is said until the rider leaves.
func _exit_tree() -> void:
	shell.imports.forget()


func escape() -> void:
	shell.go("home")


func compose() -> Control:
	var bring := UI.button("Import…", "", ask_for_file, Tokens.BAR_BUTTON)
	bring.name = "Import"
	bring.disabled = not shell.is_ready_for_commands() or shell.imports.is_running()
	bring.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var make := UI.button("New workout", "", func() -> void: open_editor(NEW), Tokens.BAR_BUTTON)
	make.name = "New"
	make.disabled = not shell.is_ready_for_commands()
	make.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var column := UI.vbox(8, [UI.hbox(10, [UI.expand(UI.label("Workouts", "H2")), make, bring])])
	var library := CoreTypes.library(core)
	var workouts: Array[CoreTypes.WorkoutCard] = []
	if library:
		workouts = library.workouts
	var report := shell.imports.report()
	if report:
		column.add_child(report)
	if not library:
		column.add_child(UI.label("Reading the library…", "Muted"))
	if library and workouts.is_empty():
		# Not a dead end: the coach is who makes them.
		column.add_child(UI.paragraph("There are no workouts yet. Your coach can make them with you.", "Muted"))
		column.add_child(UI.hbox(0, [UI.button("Ask your coach", "Primary",
			func() -> void: shell.go("home", {"coach": true}), Tokens.BAR_BUTTON)]))
	# The core puts them in order and says what each group is called.
	var heading := ""
	var first: Button = null
	for workout in workouts:
		if workout.group_text != heading:
			heading = workout.group_text
			column.add_child(UI.margin(UI.caps(heading), 0, 12, 0, 0))
		var row := _row(workout)
		column.add_child(row)
		if not first:
			first = row.find_child("Ride", true, false) as Button
	if first:
		_take_keyboard.call_deferred(first)
	column.custom_minimum_size.x = minf(WIDTH, maxf(size.x - 48.0, 0.0))
	column.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	var scroll := UI.scroll(UI.margin(column, 24, 20))
	scroll.set_meta("scroll_key", "workouts")
	return scroll


## Opens the editor with a command of the core, and goes to it. A draft with
## changes that waits there is asked about first, as on leaving it.
func open_editor(command: Variant) -> void:
	var state := CoreTypes.workout_editor(core)
	if state and state.editor and state.editor.is_changed:
		var to := shell
		LeaveQuestion.ask(to, str(state.editor.cancel.confirm_text), _open.bind(command),
			func() -> void: to.go("workout_editor"))
		return
	_open(command)


func _open(command: Variant) -> void:
	var from := shell
	var result: Dictionary = await core.send(command)
	if not is_instance_valid(from):
		return
	if result.get("ok", false):
		from.go("workout_editor")
	else:
		var failure: Dictionary = result.get("failure", {})
		from.core.failed.emit(str(failure.get("message", "The core refused the command.")))


## What else can be done with a workout; "Ride" is on its row.
func _menu(workout: CoreTypes.WorkoutCard, at: Vector2) -> void:
	var offers: Array[CoreTypes.Offer] = []
	offers.assign(workout.offers.filter(func(offer: CoreTypes.Offer) -> bool:
		return offer.action != CoreTypes.Action.RIDE))
	var menu := OfferMenu.new(offers)
	menu.picked.connect(func(command: Variant) -> void:
		shell.close_popover()
		if command is Dictionary and command.has("open_workout_editor"):
			open_editor(command)
		else:
			shell.carry_out(command))
	shell.open_menu(menu, at)


## The computer's own file dialog, for a workout or a plan.
func ask_for_file() -> void:
	if file_dialog == null:
		file_dialog = UI.files_dialog("Import files", PackedStringArray(ImportRun.FILTERS), import_files)
		# Internal, so that a rebuild of the screen leaves it open.
		add_child(file_dialog, false, Node.INTERNAL_MODE_BACK)
	file_dialog.popup_centered(Vector2i(800, 560))


func import_files(paths: PackedStringArray) -> void:
	shell.imports.start(core, paths)


## So that the arrows work at once, unless something has the keyboard already.
func _take_keyboard(button: Button) -> void:
	if is_instance_valid(button) and button.is_inside_tree() and get_viewport().gui_get_focus_owner() == null:
		button.grab_focus(true)


func _row(workout: CoreTypes.WorkoutCard) -> Control:
	var preview := workout.preview
	var name_label := UI.label(workout.name, "Subtitle")
	name_label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var words := UI.vbox(2, [name_label, UI.label(preview.facts_text, "SmallMuted")])
	if preview.problem_text != null:
		var why := UI.paragraph(str(preview.problem_text), "SmallMuted", 1.35)
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		words.add_child(why)
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var line := UI.hbox(16, [UI.expand(words)])
	if layout_key() == "wide":
		var profile := ProfileView.new(preview.raw.blocks, 32, 1.0, 1.0, preview.sentence)
		profile.custom_minimum_size.x = 220
		profile.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		line.add_child(profile)
	var ride := UI.button("Ride", "",
		func() -> void: shell.prepare_ride({"workout": workout.id}), Tokens.BAR_BUTTON)
	ride.name = "Ride"
	ride.set_meta("focus_key", "ride " + workout.id)
	ride.disabled = not shell.is_ready_for_commands()
	ride.custom_minimum_size.x = 72
	ride.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	line.add_child(ride)
	var more := UI.button("…", "Quiet", Callable(), Tokens.BAR_BUTTON)
	more.name = "More"
	more.custom_minimum_size.x = 32
	more.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	more.accessibility_name = "More: " + workout.name
	more.tooltip_text = "More"
	more.set_meta("focus_key", "more " + workout.id)
	more.disabled = not shell.is_ready_for_commands()
	more.pressed.connect(func() -> void: _menu(workout, more.get_global_rect().end))
	line.add_child(more)
	var row := UI.panel("Row", line)
	row.tooltip_text = workout.description
	return row
