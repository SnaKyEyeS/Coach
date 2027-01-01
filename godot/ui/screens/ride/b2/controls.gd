extends "res://ui/screens/ride/b2/piece.gd"
## The ride's buttons, on both screens: what appears when the mouse moves and goes
## again when it rests. Pause and end at the top right, the intensity above the
## power, and under the step at the top left what is done with the step. It covers
## the screen and lets the mouse through everywhere but on its buttons.

signal pause_wanted
signal end_wanted
signal easier_wanted
signal harder_wanted
signal back_wanted
signal minute_wanted
signal skip_wanted
## The rail shows its own controls with these.
signal shown_changed(shown: bool)

const OverlayButton := preload("res://ui/screens/ride/b2/overlay_button.gd")
const RideKeys := preload("res://ui/screens/ride/parts/ride_keys.gd")
const IDLE := 3.0

var caption := "Intensity 100 %"
## The keys of the gears, told in a line; "" in a ride without them. With gears the
## arrows are theirs, and the intensity has its buttons only.
var shifting := ""
var shown := false
## The ride is dimmed, paused or at its end: nothing under the dimming can be
## pressed, so no button is shown there.
var covered := false
## Whether there is a step, is in its last seconds, and has another after it.
var has_step := false
var closing := false
var has_next := true
var skip_text := ""
## Where Back and +1 min, and under them Skip, stand: their top left corners, and
## the bottom left corner of the intensity's panel, in design units; a foot below 0
## is above the foot of the screen, where the power card is. The defaults are the
## places over a world.
var step_at := Vector2(24, 200)
var skip_at := Vector2(16, 262)
var intensity_at := Vector2(16, -256)

var pause: OverlayButton
var end: OverlayButton
var easier: OverlayButton
var harder: OverlayButton
var back: OverlayButton
var minute: OverlayButton
var skip: OverlayButton
var idle := Timer.new()


func _init(on_page := false) -> void:
	super()
	page = on_page
	pause = OverlayButton.new("Pause", RideKeys.PAUSE_HINT, "main", page)
	end = OverlayButton.new("End", RideKeys.END_HINT, "end", page)
	easier = OverlayButton.new(RideKeys.EASIER_HINT, "", "plain", page)
	harder = OverlayButton.new(RideKeys.HARDER_HINT, "", "plain", page)
	back = OverlayButton.new("Back", "", "plain", page)
	minute = OverlayButton.new("+1 min", "", "plain", page)
	skip = OverlayButton.new("", RideKeys.SKIP_HINT, "plain", page)
	back.back_sign = true
	skip.design_font = 16
	for button in _buttons():
		button.visible = false
		add_child(button)
	easier.design_font = 16
	harder.design_font = 16
	pause.pressed.connect(func() -> void: pause_wanted.emit())
	end.pressed.connect(func() -> void: end_wanted.emit())
	easier.pressed.connect(func() -> void: easier_wanted.emit())
	harder.pressed.connect(func() -> void: harder_wanted.emit())
	back.pressed.connect(func() -> void: back_wanted.emit())
	minute.pressed.connect(func() -> void: minute_wanted.emit())
	skip.pressed.connect(func() -> void: skip_wanted.emit())
	idle.one_shot = true
	idle.wait_time = IDLE
	idle.timeout.connect(rest)
	add_child(idle)
	resized.connect(arrange)


func _buttons() -> Array:
	return [pause, end, easier, harder, back, minute, skip]


func _input(event: InputEvent) -> void:
	if event is InputEventMouseMotion and is_visible_in_tree():
		wake()


func cover(is_covered: bool) -> void:
	covered = is_covered
	if covered:
		idle.stop()
		_show(false)


func wake() -> void:
	if covered:
		return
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


## Only what is offered, while the controls are shown; of the step's, only while
## there is one and its last seconds are not being counted down.
func _show_offered() -> void:
	var with_step := has_step and not closing
	for button: OverlayButton in _buttons():
		var of_step: bool = button in [back, minute, skip]
		button.visible = shown and button.get_meta("offered", true) and (with_step or not of_step) \
			and (button != skip or has_next)


func changed() -> void:
	arrange()
	super()


func arrange() -> void:
	if not pause:
		return
	easier.text = RideKeys.EASIER_HINT if shifting.is_empty() else "−"
	harder.text = RideKeys.HARDER_HINT if shifting.is_empty() else "+"
	skip.text = skip_text
	skip.set_meta("focus_key", skip_text)
	_show_offered()
	var screen := size / maxf(k, 1e-6)
	_put(pause, Rect2(screen.x - 284, 24, 141, 40))
	_put(end, Rect2(screen.x - 133, 24, 109, 40))
	var at := _intensity_corner()
	_put(easier, Rect2(at.x + 16, at.y - 48, 98, 36))
	_put(harder, Rect2(at.x + 122, at.y - 48, 98, 36))
	_put(back, Rect2(step_at.x, step_at.y, 105, 40))
	_put(minute, Rect2(step_at.x + 113, step_at.y, 95, 40))
	_put(skip, Rect2(skip_at.x, skip_at.y, 292, 36))
	skip.fit_text()


func _intensity_corner() -> Vector2:
	var screen := size / maxf(k, 1e-6)
	return Vector2(intensity_at.x, intensity_at.y if intensity_at.y >= 0.0 else screen.y + intensity_at.y)


func _put(button: OverlayButton, design: Rect2) -> void:
	button.set_scale_factor(k)
	button.position = (design.position * k).round()
	button.size = (design.size * k).round()


func paint() -> void:
	if not shown:
		return
	var screen := size / maxf(k, 1e-6)
	panel(box(screen.x - 292, 16, 276, 56))
	# Over a world the rail is the ground of the step's buttons.
	if page and back.visible or page and skip.visible:
		panel(box(step_at.x - 8, step_at.y - 8, 308, skip_at.y + 44 - step_at.y + 8))
	# A ride with gears may offer no intensity: then only the keys are told.
	var intensity: bool = easier.get_meta("offered", true) or harder.get_meta("offered", true)
	var tall := 82.0 if shifting.is_empty() else 104.0 if intensity else 36.0
	var at := _intensity_corner()
	panel(box(at.x, at.y - tall, 236, tall))
	if not shifting.is_empty():
		words(at.x + 16, at.y - (80 if intensity else 12), shifting, 14, "soft")
	if not intensity:
		return
	words(at.x + 16, at.y - 56, caption.to_upper(), 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
