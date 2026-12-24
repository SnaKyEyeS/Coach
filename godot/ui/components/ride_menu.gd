class_name RideMenu
extends VBoxContainer
## The ways into a ride from any screen: the session planned next, a free ride,
## or a workout of the rider's choosing. It says what was picked; the shell
## carries it out.

## A ride to prepare, as the core's `choose` takes it.
signal picked(choice: Variant)
signal workouts_wanted

## Whether there is a Workouts screen to choose from. Until there is, nothing
## offers to go to one.
const HAS_WORKOUTS := false

var _take_focus := false


## With `take_focus` (opened by a key) the first entry has the keyboard at once.
func _init(calendar: Dictionary, take_focus := false) -> void:
	_take_focus = take_focus
	add_theme_constant_override("separation", 6)
	var next: Variant = calendar.get("next")
	if next:
		var heading := "Today's session" if next.date == calendar.today else "Next session · " + str(next.day)
		add_child(UI.label(heading, "SmallMuted"))
		var words := PackedStringArray([str(next.title)])
		var duration := Format.span(next.get("duration"))
		if duration:
			words.append(duration)
		_entry(" · ".join(words), "next", func() -> void: picked.emit({"session": next.id}), "Primary")
	_entry("Free ride", "free", func() -> void: picked.emit("free"))
	if HAS_WORKOUTS:
		_entry("Choose a workout…", "workouts", func() -> void: workouts_wanted.emit())


func _entry(text: String, key: String, pressed: Callable, variation := "") -> void:
	var button := UI.button(text, variation, pressed, Tokens.BAR_BUTTON)
	button.alignment = HORIZONTAL_ALIGNMENT_LEFT
	button.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	button.set_meta("focus_key", "ride " + key)
	add_child(button)
	if _take_focus:
		_take_focus = false
		button.ready.connect(func() -> void: button.grab_focus())
