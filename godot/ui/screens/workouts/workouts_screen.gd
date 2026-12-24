extends Screen
## The library in its plain form: every workout with what it amounts to, under
## the plan it belongs to, and "Ride" on each. The arrows move from one "Ride"
## to the next and Enter takes it.

## The widest the list gets (design pixels).
const WIDTH := 900
## Below this width the profile gives its room to the name.
const NARROW := 700


func watched() -> Array[String]:
	return ["library"]


func layout_key() -> String:
	return "narrow" if size.x < NARROW else "wide"


func escape() -> void:
	shell.go("home")


func compose() -> Control:
	var column := UI.vbox(8, [UI.label("Workouts", "H2")])
	var library := CoreTypes.library(core)
	var workouts: Array[CoreTypes.WorkoutCard] = []
	if library:
		workouts = library.workouts
	else:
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
