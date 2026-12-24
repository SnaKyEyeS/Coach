extends "res://ui/screens/ride/b2/piece.gd"
## What appears when the mouse moves and goes again when it rests: pause and end
## at the top right, the intensity above the power tile. It covers the screen and
## lets the mouse through everywhere but on its buttons.

signal pause_wanted
signal end_wanted
signal easier_wanted
signal harder_wanted
## The rail shows its own controls with these.
signal shown_changed(shown: bool)

const OverlayButton := preload("res://ui/screens/ride/b2/overlay_button.gd")
const IDLE := 3.0

var caption := "Intensity 100 %"
## How the gears are shifted, "" in a ride without them: the arrows are theirs
## then, and the intensity has its buttons only.
var shifting := ""
var easier_text := "− ↓"
var harder_text := "+ ↑"
var shown := false

var pause := OverlayButton.new("Pause", "Space", "main")
var end := OverlayButton.new("End", "Esc", "end")
var easier := OverlayButton.new("− ↓")
var harder := OverlayButton.new("+ ↑")
var idle := Timer.new()


func _init() -> void:
	super()
	for button in _buttons():
		button.visible = false
		add_child(button)
	easier.design_font = 16
	harder.design_font = 16
	pause.pressed.connect(func() -> void: pause_wanted.emit())
	end.pressed.connect(func() -> void: end_wanted.emit())
	easier.pressed.connect(func() -> void: easier_wanted.emit())
	harder.pressed.connect(func() -> void: harder_wanted.emit())
	idle.one_shot = true
	idle.wait_time = IDLE
	idle.timeout.connect(rest)
	add_child(idle)
	resized.connect(arrange)


func _buttons() -> Array:
	return [pause, end, easier, harder]


func _input(event: InputEvent) -> void:
	if event is InputEventMouseMotion and is_visible_in_tree():
		wake()


func wake() -> void:
	if idle.is_inside_tree():
		idle.start()
	_show(true)


## The mouse has rested: the controls go, unless it or the keyboard is on one.
func rest() -> void:
	for button: OverlayButton in _buttons():
		if button.is_hovered() or button.has_focus():
			idle.start()
			return
	_show(false)


func _show(now_shown: bool) -> void:
	if shown == now_shown:
		return
	shown = now_shown
	_show_offered()
	queue_redraw()
	shown_changed.emit(shown)


## Only what is offered, while the controls are shown.
func _show_offered() -> void:
	for button: OverlayButton in _buttons():
		button.visible = shown and button.get_meta("offered", true)


func changed() -> void:
	arrange()
	super()


func arrange() -> void:
	if not pause:
		return
	easier.text = easier_text if shifting.is_empty() else "−"
	harder.text = harder_text if shifting.is_empty() else "+"
	_show_offered()
	var screen := size / maxf(k, 1e-6)
	_put(pause, Rect2(screen.x - 292, 26, 141, 56))
	_put(end, Rect2(screen.x - 141, 26, 109, 56))
	_put(easier, Rect2(32, screen.y - 314, 98, 46))
	_put(harder, Rect2(138, screen.y - 314, 98, 46))


func _put(button: OverlayButton, design: Rect2) -> void:
	button.set_scale_factor(k)
	button.position = (design.position * k).round()
	button.size = (design.size * k).round()


func paint() -> void:
	if not shown:
		return
	var screen := size / maxf(k, 1e-6)
	panel(box(screen.x - 308, 16, 292, 76))
	# A ride with gears may offer no intensity: then only the keys are told.
	var intensity: bool = easier.get_meta("offered", true) or harder.get_meta("offered", true)
	var tall := 92.0 if shifting.is_empty() else 114.0 if intensity else 36.0
	panel(box(16, screen.y - 256 - tall, 236, tall))
	if not shifting.is_empty():
		var keys := "↑ ↓ shift · G mode" if shifting != CoreTypes.ShiftingWord.MANUAL \
			else "↑ ↓ shift · ← → ring · G mode"
		words(32, screen.y - (346 if intensity else 268), keys, 14, "soft")
	if not intensity:
		return
	words(32, screen.y - 322, caption.to_upper(), 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
