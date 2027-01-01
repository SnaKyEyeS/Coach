extends "res://ui/screens/ride/b2/piece.gd"
## The ride's buttons, on both screens: what appears when the mouse moves and goes
## again when it rests. Over a world Pause and End are at the top right, the
## intensity above the power, and under the step at the top left what is done with
## the step. On the plain screen they are one row in a band of its own (`row`). It
## covers the screen and lets the mouse through everywhere but on its buttons.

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
## The room between the intensity's two buttons in the row, for what is said there.
const ROW_MIDDLE := 320.0
## The corner of the rail over a world, where `layout.gd` places it.
const RAIL := Vector2(16, 16)

var caption := "Intensity 100 %"
## The keys of the gears, told in a line; "" in a ride without them. With gears the
## arrows are theirs, and the intensity has its buttons only.
var shifting := ""
var shown := false
## Something is asked of the rider, or the ride waits for him under a prompt:
## until that is answered no button of the ride is there to be pressed.
var covered := false
## Whether there is a step, is in its last seconds, and has another after it.
var has_step := false
var closing := false
var has_next := true
var skip_text := ""
## The band of the one row, in design units: Back, +1 min and Skip at its left, the
## intensity in its middle, Pause and End at its right. Empty over a world, where
## the buttons stand at the places below.
var row := Rect2()
## How long the buttons take to come and to go; 0 over a world.
var fade_s := 0.0

var pause: OverlayButton
var end: OverlayButton
var easier: OverlayButton
var harder: OverlayButton
var back: OverlayButton
var minute: OverlayButton
var skip: OverlayButton
var idle := Timer.new()
var _fade: Tween
## Gone for the rider, still to be seen while they fade.
var _leaving := false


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
		# At once: they lie under the dimming.
		_end_fade()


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
	_end_fade()
	if fade_s > 0.0 and is_inside_tree():
		_leaving = not shown
		modulate.a = 1.0 if _leaving else 0.0
		_fade = create_tween()
		_fade.tween_property(self, "modulate:a", 0.0 if _leaving else 1.0, fade_s)
		_fade.tween_callback(_end_fade)
	_show_offered()
	queue_redraw()
	shown_changed.emit(shown)


func _end_fade() -> void:
	if _fade != null:
		_fade.kill()
		_fade = null
	modulate.a = 1.0
	if _leaving:
		_leaving = false
		_show_offered()
		queue_redraw()


## Only what is offered, while the controls are shown; of the step's, only while
## there is one and its last seconds are not being counted down.
func _show_offered() -> void:
	var with_step := has_step and not closing
	for button: OverlayButton in _buttons():
		var of_step: bool = button in [back, minute, skip]
		button.visible = (shown or _leaving) and button.get_meta("offered", true) and (with_step or not of_step) \
			and (button != skip or has_next)


func changed() -> void:
	arrange()
	super()


## The height the buttons take, in pixels: their text has a smallest size.
func height() -> float:
	var high := 40.0 * k
	for button: OverlayButton in _buttons():
		high = maxf(high, button.get_combined_minimum_size().y)
	return ceilf(high)


func arrange() -> void:
	if not pause:
		return
	easier.text = RideKeys.EASIER_HINT if shifting.is_empty() else "−"
	harder.text = RideKeys.HARDER_HINT if shifting.is_empty() else "+"
	skip.text = skip_text
	skip.set_meta("focus_key", skip_text)
	_show_offered()
	if row.has_area():
		_arrange_row()
	else:
		_arrange_corners()
	_keep_words_whole()


func _arrange_corners() -> void:
	var screen := size / maxf(k, 1e-6)
	_put(pause, Rect2(screen.x - 284, 24, 141, 40))
	_put(end, Rect2(screen.x - 133, 24, 109, 40))
	var foot := screen.y - 256
	_put(easier, Rect2(32, foot - 48, 98, 36))
	_put(harder, Rect2(138, foot - 48, 98, 36))
	_put(back, Rect2(40, 208, 105, 40), RAIL)
	_put(minute, Rect2(153, 208, 95, 40), RAIL)
	_put(skip, Rect2(32, 262, 292, 36), RAIL)


## In a narrow window the keys go first, from all buttons alike, so that every
## word stands whole; then "Skip to …" is only "Skip".
func _keep_words_whole() -> void:
	if [pause, end, back, minute].any(func(button: OverlayButton) -> bool: return not button.holds()):
		for button: OverlayButton in _buttons():
			button.strip()
	skip.fit_text()
	if not skip.holds() and not skip.bare:
		skip.strip()
		skip.fit_text()
	if not skip.holds():
		skip.text = "Skip"


## As large as over a world, each in the middle of the band.
func _arrange_row() -> void:
	var middle := row.get_center().x
	_centred(back, row.position.x, 105, 40)
	_centred(minute, row.position.x + 113, 95, 40)
	_centred(skip, row.position.x + 216, 292, 36)
	_centred(easier, middle - ROW_MIDDLE / 2.0 - 98, 98, 36)
	_centred(harder, middle + ROW_MIDDLE / 2.0, 98, 36)
	_centred(pause, row.end.x - 258, 141, 40)
	_centred(end, row.end.x - 109, 109, 40)


func _centred(button: OverlayButton, x: float, wide: float, design_high: float) -> void:
	var high := maxf(design_high, button.get_combined_minimum_size().y / maxf(k, 1e-6))
	_put(button, Rect2(x, row.get_center().y - high / 2.0, wide, high))


## `from` is the corner of the panel the button stands on, rounded on its own as
## the panel is.
func _put(button: OverlayButton, design: Rect2, from := Vector2.ZERO) -> void:
	button.set_scale_factor(k)
	button.position = (from * k).round() + ((design.position - from) * k).round()
	button.size = (design.size * k).round()


func paint() -> void:
	if not (shown or _leaving):
		return
	if row.has_area():
		_paint_row()
		return
	var screen := size / maxf(k, 1e-6)
	panel(box(screen.x - 292, 16, 276, 56))
	# A ride with gears may offer no intensity: then only the keys are told.
	var intensity: bool = easier.get_meta("offered", true) or harder.get_meta("offered", true)
	var tall := 82.0 if shifting.is_empty() else 104.0 if intensity else 36.0
	var at := Vector2(16, screen.y - 256)
	panel(box(at.x, at.y - tall, 236, tall))
	if not shifting.is_empty():
		words(at.x + 16, at.y - (80 if intensity else 12), shifting, 14, "soft")
	if not intensity:
		return
	words(at.x + 16, at.y - 56, caption.to_upper(), 14, "muted", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)


## In the row there is no panel: the band holds nothing else. Between the two
## buttons stands the intensity, with gears their keys under it.
func _paint_row() -> void:
	var x := row.get_center().x
	var y := row.get_center().y
	var lines: Array[Array] = []
	if easier.get_meta("offered", true) or harder.get_meta("offered", true):
		lines.append([caption.to_upper(), "muted", 1])
	if not shifting.is_empty():
		lines.append([shifting, "soft", 0])
	for i in lines.size():
		words(x, y + 5.0 + (i - (lines.size() - 1) / 2.0) * 19.0, lines[i][0], 14, lines[i][1], "regular",
			HORIZONTAL_ALIGNMENT_CENTER, lines[i][2])
