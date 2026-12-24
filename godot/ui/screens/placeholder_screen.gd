extends Screen
## A page whose mock-up is not approved yet. It says so and nothing more.

const NAMES := {"workouts": "Workouts", "devices": "Devices", "settings": "Settings"}


func compose() -> Control:
	var name_of: String = NAMES.get(shell.screen_name, "Page")
	var box := UI.vbox(12, [
		UI.label(name_of, "H2"),
		UI.paragraph("This screen is not built yet: its mock-up is waiting for a review.", "Muted"),
		UI.paragraph("To ride now, go back to the calendar and choose a session or a free ride.", "Muted"),
		UI.hbox(0, [UI.button("Back to the calendar", "Primary", func() -> void: shell.go("home"))]),
	])
	return UI.margin(box, 24, 24)


func escape() -> void:
	shell.go("home")
