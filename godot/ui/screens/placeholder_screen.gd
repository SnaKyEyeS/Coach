extends Screen
## A page whose mock-up is not approved yet. It says so and nothing more.

const NAMES := {"workouts": "Workouts", "devices": "Devices", "settings": "Settings"}


func compose() -> Control:
	var name_of: String = NAMES.get(shell.screen_name, "Page")
	var box := UI.vbox(12, [
		UI.label(name_of, "H2"),
		UI.paragraph("This screen is not built yet: its mock-up is waiting for a review.", "Muted"),
	])
	return UI.margin(box, 24, 24)


func escape() -> void:
	shell.go("home")
