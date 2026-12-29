class_name TopBar
extends PanelContainer
## The mark, the pages, the coach, and the way into a ride; a page's own controls
## are on the page. It spans the window, whatever the page's width, and wraps
## onto a second line when the window is too narrow.

signal chosen(screen: String)
signal ride_wanted
signal coach_wanted

## The room at each side of a page's name, as `ThemeBuilder` pads it.
const NAV_SIDE := 14
## The width of the coach's button: its word fits it in both of its letters.
const COACH_BUTTON := 74.0
## The mark on the outline of the coach's button, at its top right corner: how
## far in from the right and down from the top the one dot's middle is, and its
## size; then the three dots, the last of them in the same place but a little
## higher, on the outline, the step between them and their size.
const BADGE_IN := Vector2(4.0, 3.0)
const UNREAD_RADIUS := 4.5
const DOT_STEP := 7.0
const DOT_RADIUS := 2.5
const DOTS_DOWN := 2.0
## The bar's ground around a mark, so that it stands clear of the outline.
const RING := 1.5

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


func _init(current: String, can_ride := true) -> void:
	theme_type_variation = "Bare"
	var brand := _brand(current == "home" or current in _under("home"))
	var pages := UI.hbox(4)
	for page in PAGES:
		var id: String = page[0]
		var here := id == current or current in _under(id)
		var button := UI.button(page[1], "NavCurrent" if here else "Nav",
			func() -> void: chosen.emit(id), Tokens.BAR_BUTTON)
		button.set_meta("page", id)
		# As wide lit as not, in the heavier letters of the current page.
		button.custom_minimum_size.x = ceilf(Fonts.face("medium").get_string_size(page[1],
			HORIZONTAL_ALIGNMENT_LEFT, -1, Tokens.size("body")).x) + 2 * NAV_SIDE
		pages.add_child(button)
	brand.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	pages.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var start := UI.hbox(28, [brand, pages])
	UI.expand(start)
	var row := UI.flow(28, [start])
	# What wraps onto a line of its own stays at the window's right end.
	row.alignment = FlowContainer.ALIGNMENT_END
	coach_button = UI.button("Coach", "", func() -> void: coach_wanted.emit(), Tokens.BAR_BUTTON)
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
	var margin := UI.margin(row, Tokens.BAR_SIDE, 6)
	margin.custom_minimum_size.y = Tokens.TOP_BAR - 1
	add_child(UI.vbox(0, [margin, UI.rule()]))


## The coach's button: pressed while his drawer is open. On its outline, three
## small dots in a wave while an answer is being made, else one dot when something
## waits unread. Nothing of it takes room.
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


## Where the one dot's middle is, in the coach's button.
func badge() -> Vector2:
	return Vector2(coach_button.size.x - BADGE_IN.x, BADGE_IN.y)


## How high dot `index` is in the wave, from 0 to 1: each in turn rises, then
## settles.
static func lift(index: int, phase: float) -> float:
	var local := fposmod(phase - index * 0.15, 1.0)
	return sin(local / 0.45 * PI) if local < 0.45 else 0.0


func _draw_mark() -> void:
	var at := badge()
	var ink := Tokens.c("accent")
	if _mark.get_meta("working", false):
		var last := Vector2(at.x, DOTS_DOWN)
		var first := last - Vector2(2.0 * DOT_STEP, 0.0)
		_patch(Rect2(first, last - first).grow(DOT_RADIUS + RING))
		var phase := held_phase if held_phase >= 0.0 \
			else fposmod(Time.get_ticks_msec() / 1000.0 / Tokens.WAVE_S, 1.0)
		for i in 3:
			var up := lift(i, phase)
			Draw.dot(_mark, first + Vector2(i * DOT_STEP, -2.5 * up), DOT_RADIUS, Color(ink, 0.45 + 0.55 * up))
	elif _mark.get_meta("unread", false):
		_patch(Rect2(at, Vector2.ZERO).grow(UNREAD_RADIUS + RING))
		Draw.dot(_mark, at, UNREAD_RADIUS, ink)


func _patch(rect: Rect2) -> void:
	_mark.draw_style_box(ThemeBuilder.box(Tokens.c("bg"), Color.TRANSPARENT, floori(rect.size.y / 2.0)), rect)


## The mark, which is the way home: first in the bar and first under Tab, and lit
## while the home page or one under it is shown. The button is the mark's own
## square, so what lights it has the mark's outline.
func _brand(here: bool) -> Button:
	var button := UI.button("", "MarkCurrent" if here else "Mark",
		func() -> void: chosen.emit("home"), Tokens.BAR_BUTTON)
	button.custom_minimum_size.x = Tokens.BAR_BUTTON
	button.tooltip_text = "Home"
	button.accessibility_name = "Home"
	button.set_meta("focus_key", "home")
	var mark := CenterContainer.new()
	mark.add_child(Logo.new(Tokens.BAR_BUTTON))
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
		"settings":
			return SettingsPage.ids()
	return []
