extends Screen
## The library in its plain form: every workout with what it amounts to, under
## the plan it belongs to, and "Ride" on each. The arrows move from one "Ride"
## to the next and Enter takes it.

## The widest the list gets (design pixels).
const WIDTH := 900
## Below this width the profile gives its room to the name.
const NARROW := 700
## What the core reads as a workout or a plan; it goes by what is in the file.
const FILTERS: Array[String] = [
	"*.json, *.zwo, *.erg, *.mrc, *.fit, *.JSON, *.ZWO, *.ERG, *.MRC, *.FIT ; Workouts and plans",
	"* ; All files",
]

var file_dialog: FileDialog
## What the last import answered (`imported`), to say so under the heading.
var _imported := {}


func watched() -> Array[String]:
	return ["library"]


func layout_key() -> String:
	return "narrow" if size.x < NARROW else "wide"


func escape() -> void:
	shell.go("home")


func compose() -> Control:
	var bring := UI.button("Import…", "", ask_for_file, Tokens.BAR_BUTTON)
	bring.name = "Import"
	bring.disabled = not shell.is_ready_for_commands()
	bring.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var column := UI.vbox(8, [UI.hbox(16, [UI.expand(UI.label("Workouts", "H2")), bring])])
	var library := CoreTypes.library(core)
	var workouts: Array[CoreTypes.WorkoutCard] = []
	if library:
		workouts = library.workouts
	if not _imported.is_empty():
		column.add_child(UI.paragraph(said(_imported, workouts), "SmallMuted"))
	if not library:
		column.add_child(UI.label("Reading the library…", "Muted"))
	if library and workouts.is_empty():
		# Not a dead end: the coach is who makes them.
		column.add_child(UI.paragraph("There are no workouts yet. Your coach can make them with you.", "Muted"))
		column.add_child(UI.hbox(0, [UI.button("Ask your coach", "Primary",
			func() -> void: shell.go("home", {"coach": true}), Tokens.BAR_BUTTON)]))
	# The core lists the rider's own first, then each plan's.
	var heading := ""
	var first: Button = null
	for workout in workouts:
		var under := workout.plan.name if workout.plan else "Your own"
		if under != heading:
			heading = under
			column.add_child(UI.margin(UI.caps(under), 0, 12, 0, 0))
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


## The computer's own file dialog, for a workout or a plan.
func ask_for_file() -> void:
	if file_dialog == null:
		file_dialog = UI.file_dialog("Import a workout", PackedStringArray(FILTERS), import_file)
		# Internal, so that a rebuild of the screen leaves it open.
		add_child(file_dialog, false, Node.INTERNAL_MODE_BACK)
	file_dialog.popup_centered(Vector2i(800, 560))


func import_file(path: String) -> void:
	_imported = {}
	queue_refresh()
	# A failure is announced by `act`, with the core's reason.
	var result: Dictionary = await core.act("import_file", {"path": path})
	var answer: Variant = result.get("answer")
	if result.get("ok", false) and answer is Dictionary:
		_imported = answer.get("imported", {})
		queue_refresh()


## What an import brought, in a line. A file may turn out to hold something else
## than a workout.
static func said(imported: Dictionary, workouts: Array[CoreTypes.WorkoutCard]) -> String:
	var kind: String = imported.keys()[0]
	var what: Dictionary = imported[kind]
	var line := ""
	var left_out: Array = []
	match kind:
		"workout":
			left_out = what.left_out
			line = "Imported a workout."
			for workout in workouts:
				if workout.id == str(what.workout):
					line = "Imported “%s”." % workout.name
		"plan":
			line = "Imported a plan: %s, %s." % [_count(int(what.workouts), "workout"),
				_count(int(what.sessions), "session")]
		"course":
			left_out = what.left_out
			line = "Imported a route, not a workout."
			if not what.has_altitude:
				line += " The file has no altitude, so it is flat."
		"ride":
			line = "That file is a ride you have already." if what.is_known else "Imported a ride, not a workout."
	if not left_out.is_empty():
		line += " Left out: %s." % "; ".join(PackedStringArray(left_out))
	return line


static func _count(number: int, thing: String) -> String:
	return "%d %s%s" % [number, thing, "" if number == 1 else "s"]


## So that the arrows work at once, unless something has the keyboard already.
func _take_keyboard(button: Button) -> void:
	if is_instance_valid(button) and button.is_inside_tree() and get_viewport().gui_get_focus_owner() == null:
		button.grab_focus(true)


func _row(workout: CoreTypes.WorkoutCard) -> Control:
	var preview := workout.preview
	var name_label := UI.label(workout.name, "Subtitle")
	name_label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var facts := PackedStringArray([preview.duration.text])
	if preview.load != null:
		facts.append("estimated load " + Format.whole(preview.load))
	var words := UI.vbox(2, [name_label, UI.label(" · ".join(facts), "SmallMuted")])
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
	var row := UI.panel("Row", line)
	row.tooltip_text = workout.description
	return row
