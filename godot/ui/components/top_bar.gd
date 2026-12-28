class_name TopBar
extends PanelContainer
## The mark, the pages, whatever the page puts at the right end, and the way into
## a ride. It wraps onto a second line when the window is too narrow.

signal chosen(screen: String)
signal ride_wanted

## The width of the button around the mark.
const MARK_BUTTON := 44.0

var ride_button: Button

const PAGES := [
	["calendar", "Calendar"],
	["plans", "Plans"],
	["workouts", "Workouts"],
	["settings", "Settings"],
]


func _init(current: String, extra: Control = null, can_ride := true) -> void:
	theme_type_variation = "Bare"
	var brand := _brand(current == "home" or current in _under("home"))
	var pages := UI.hbox(4)
	for page in PAGES:
		var id: String = page[0]
		var here := id == current or current in _under(id)
		var button := UI.button(page[1], "NavCurrent" if here else "Nav",
			func() -> void: chosen.emit(id), Tokens.BAR_BUTTON)
		button.set_meta("page", id)
		pages.add_child(button)
	var row := UI.flow(28, [brand, pages])
	for child in row.get_children():
		(child as Control).size_flags_vertical = Control.SIZE_SHRINK_CENTER
	UI.expand(pages)
	if extra:
		extra.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(extra)
	ride_button = UI.button("Ride", "Primary", func() -> void: ride_wanted.emit(), Tokens.BAR_BUTTON)
	ride_button.set_meta("focus_key", "ride menu")
	ride_button.tooltip_text = "Start a ride (R)"
	ride_button.disabled = not can_ride
	ride_button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(ride_button)
	var margin := UI.margin(row, 24, 6)
	margin.custom_minimum_size.y = Tokens.TOP_BAR - 1
	add_child(UI.vbox(0, [PageColumn.new(margin, "wide"), UI.rule()]))


## The mark, which is the way home: first in the bar and first under Tab, and lit
## like a page's entry while the home page or one under it is shown.
func _brand(here: bool) -> Button:
	var button := UI.button("", "NavCurrent" if here else "Nav",
		func() -> void: chosen.emit("home"), Tokens.BAR_BUTTON)
	button.custom_minimum_size.x = MARK_BUTTON
	button.tooltip_text = "Home"
	button.accessibility_name = "Home"
	button.set_meta("focus_key", "home")
	var mark := CenterContainer.new()
	mark.add_child(Logo.new(30))
	mark.set_anchors_preset(Control.PRESET_FULL_RECT)
	mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
	button.add_child(mark)
	return button


## The screens without an entry of their own that stand under this one.
static func _under(id: String) -> Array:
	match id:
		"home":
			return ["start", "recover", "ride"]
		"plans":
			return ["plan", "plan_grid"]
		"workouts":
			return ["workout_editor"]
		"settings":
			return SettingsPage.ids()
	return []
