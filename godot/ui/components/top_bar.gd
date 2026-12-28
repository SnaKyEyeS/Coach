class_name TopBar
extends PanelContainer
## The mark, the pages, whatever the page puts at the right end, the coach, and
## the way into a ride. It wraps onto a second line when the window is too narrow.

signal chosen(screen: String)
signal ride_wanted
signal coach_wanted

## The width of the button around the mark.
const MARK_BUTTON := 44.0
## The width of the coach's button: its word and, beside it, the place of the
## three dots, kept also when there are none.
const COACH_BUTTON := 90.0
## Between its word and the dots, and between one dot and the next.
const DOTS_GAP := 7.0
const DOT_STEP := 5.0

## Where in its wave a picture or a test holds the dots, from 0 to 1; below 0
## they move with the time.
static var held_phase := -1.0

var ride_button: Button
var coach_button: Button
## What is drawn over the coach's button.
var _mark := Control.new()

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
	coach_button = UI.button("Coach", "", func() -> void: coach_wanted.emit(), Tokens.BAR_BUTTON)
	coach_button.alignment = HORIZONTAL_ALIGNMENT_LEFT
	coach_button.set_meta("focus_key", "coach")
	# As wide in each of its states.
	coach_button.custom_minimum_size.x = COACH_BUTTON
	_mark.name = "Mark"
	_mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_mark.set_anchors_preset(Control.PRESET_FULL_RECT)
	_mark.draw.connect(_draw_mark)
	coach_button.add_child(_mark)
	coach_button.tooltip_text = "Ask your coach (C)"
	coach_button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(coach_button)
	ride_button = UI.button("Ride", "Primary", func() -> void: ride_wanted.emit(), Tokens.BAR_BUTTON)
	ride_button.set_meta("focus_key", "ride menu")
	ride_button.tooltip_text = "Start a ride (R)"
	ride_button.disabled = not can_ride
	ride_button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(ride_button)
	var margin := UI.margin(row, 24, 6)
	margin.custom_minimum_size.y = Tokens.TOP_BAR - 1
	add_child(UI.vbox(0, [margin, UI.rule()]))


## The coach's button: pressed while his drawer is open, three small dots beside
## its word while an answer is being made, a dot at its corner when something
## waits unread. None of them changes its width.
func show_coach(open: bool, is_working: bool, is_unread: bool) -> void:
	coach_button.theme_type_variation = "CoachOpen" if open else ""
	coach_button.tooltip_text = "Ask your coach (C)"
	if is_working:
		coach_button.tooltip_text = "Your coach is working (C)"
	elif is_unread:
		coach_button.tooltip_text = "Your coach has something for you (C)"
	_mark.visible = is_working or is_unread
	_mark.set_meta("working", is_working)
	_mark.set_meta("unread", is_unread)
	_mark.queue_redraw()
	set_process(is_working)


func _ready() -> void:
	# The engine starts every `_process` here; it runs only while a turn does.
	set_process(_mark.get_meta("working", false))


func _process(_delta: float) -> void:
	_mark.queue_redraw()


## How high dot `index` is in the wave, from 0 to 1: each in turn rises, then
## settles.
static func lift(index: int, phase: float) -> float:
	var local := fposmod(phase - index * 0.15, 1.0)
	return sin(local / 0.45 * PI) if local < 0.45 else 0.0


func _draw_mark() -> void:
	var ink := Tokens.c("accent")
	if _mark.get_meta("working", false):
		# On the line the word stands on.
		var font := coach_button.get_theme_font("font")
		var letters := coach_button.get_theme_font_size("font_size")
		var word := font.get_string_size(coach_button.text, HORIZONTAL_ALIGNMENT_LEFT, -1, letters).x
		var left := coach_button.get_theme_stylebox("normal").content_margin_left + word + DOTS_GAP
		var line := (_mark.size.y - font.get_height(letters)) / 2.0 + font.get_ascent(letters)
		var phase := held_phase if held_phase >= 0.0 \
			else fposmod(Time.get_ticks_msec() / 1000.0 / Tokens.WAVE_S, 1.0)
		var ink_of := coach_button.get_theme_color("font_color")
		for i in 3:
			var up := lift(i, phase)
			Draw.dot(_mark, Vector2(left + i * DOT_STEP, line - 1.5 - 3.0 * up), 1.5,
				Color(ink_of, 0.45 + 0.55 * up))
	if _mark.get_meta("unread", false):
		Draw.dot(_mark, Vector2(_mark.size.x - 6.0, 7.0), 3.5, ink)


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
