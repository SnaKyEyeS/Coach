class_name SafeAnswers
## What every question before something is done has: a press that was meant for what
## stood there before is no answer to it, and the safe answer comes first, with the
## keyboard. A press that began before the question was shown never reaches its
## buttons; the second of a double click does, and is turned away here.

## Presses this close after one that was turned away are of the same run of clicks.
const RUN_MS := 500

static var _turned_away := -RUN_MS


## The two answers side by side. `is_new` is false where the question is drawn again
## and the keyboard is where the rider left it.
static func row(safe: Button, other: Button, gap := 8, is_new := true) -> HFlowContainer:
	pair(safe, other)
	if is_new:
		focus(safe)
	return UI.flow(gap, [safe, other])


## Guards both answers of a question. A press that is turned away leaves the
## keyboard on the safe one.
static func pair(safe: Button, other: Button, enter_only := false) -> void:
	for button: Button in [safe, other]:
		guard(button, enter_only)
		button.set_meta("safe_answer", safe)


## Keeps `button` from taking the second press of a double click for its answer.
## With `enter_only`, over a ride, Space answers nothing: it is the key that
## pauses and goes on.
static func guard(button: BaseButton, enter_only := false) -> void:
	# The first word on a button holds.
	if button.has_meta("guarded"):
		return
	button.set_meta("guarded", true)
	button.gui_input.connect(_look.bind(button, enter_only))


## The keyboard goes to `button` once it is shown; called before it is in the tree.
static func focus(button: Control) -> void:
	button.ready.connect(func() -> void: _hold.call_deferred(button))


## A frame later: a list that hangs over a pop-up has its place by then, and the
## pop-up does not scroll after it.
static func _hold(button: Variant) -> void:
	if not is_instance_valid(button) or not (button as Control).is_inside_tree():
		return
	await (button as Control).get_tree().process_frame
	if is_instance_valid(button) and (button as Control).is_inside_tree():
		(button as Control).grab_focus()


static func _look(event: InputEvent, button: BaseButton, enter_only: bool) -> void:
	var key := event as InputEventKey
	if enter_only and key != null and key.keycode == KEY_SPACE:
		button.accept_event()
		return
	var press := event as InputEventMouseButton
	if press == null or press.button_index != MOUSE_BUTTON_LEFT or not press.pressed:
		return
	var now := Time.get_ticks_msec()
	if press.double_click or now - _turned_away < RUN_MS:
		_turned_away = now
		button.accept_event()
		# The press has given it the keyboard, and Enter would then answer with it.
		var safe: Variant = button.get_meta("safe_answer", null)
		if is_instance_valid(safe):
			(safe as Control).grab_focus()
		else:
			button.release_focus()
