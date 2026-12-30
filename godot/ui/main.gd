extends Node
## Starts the interface: the shell over the core, scaled to the chosen zoom.

const Quit := preload("res://ui/quit.gd")
const GraphicsCard := preload("res://ui/graphics_card.gd")
const WorldPreparer := preload("res://ui/screens/ride/world_preparer.gd")

var shell: Shell
var _closing := false


func _ready() -> void:
	var core: CoreProxy = get_node("/root/Core")
	shell = Shell.new(core, CoachChat.new(core))
	shell.zoom_wanted.connect(_zoom)
	shell.close_wanted.connect(_close)
	add_child(shell)
	# Idle screens draw only on change; sleeping longer between looks at the
	# input costs little delay and less power (changed by the ride screen).
	OS.low_processor_usage_mode = true
	OS.low_processor_usage_mode_sleep_usec = 16000
	# Closing is answered here, to say so first: see `_close`.
	get_tree().auto_accept_quit = false
	var checking := "--check" in OS.get_cmdline_user_args()
	# Only with the real core: the worlds it lists are the ones ridden.
	if core.is_real() and WorldSlot.can_draw() and not checking:
		add_child(WorldPreparer.new(shell))
	# The quality of the worlds decides the card: the app may start again on another.
	# A check tells too, or the launcher would take its card for one that does not work.
	if core.is_real():
		var card := GraphicsCard.new(core, _close)
		card.may_move = not checking
		add_child(card)
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--measure="):
			add_child(load("res://ui/dev/measure.gd").new(shell, argument.trim_prefix("--measure=")))
		elif argument == "--check":
			_check(core)


## For `./coach --check`: closes once the core has been heard from.
func _check(core: CoreProxy) -> void:
	while core.status() != "ready":
		await core.connection_changed
	# A few frames, so that what arrived has been drawn.
	await get_tree().create_timer(1.0).timeout
	print("coach: ready, showing %s" % shell.screen_name)
	_close()


func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST and not _closing:
		# Says yes by `close_wanted`, after asking where there is something to ask.
		shell.request_close()


## The window goes, the host is left in good order, and the engine quits; if it
## does not come to an end, it is ended (`quit.gd`).
func _close() -> void:
	if _closing:
		return
	_closing = true
	(get_node("/root/Core") as CoreProxy).leave()
	Quit.watch()
	# Heeded by few tiling compositors: there the window goes with the process.
	if DisplayServer.get_name() != "headless":
		DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_MINIMIZED)
	get_tree().quit()


func _zoom(factor: float) -> void:
	if not is_equal_approx(get_window().content_scale_factor, factor):
		get_window().content_scale_factor = factor
