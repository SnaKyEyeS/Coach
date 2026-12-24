extends Node
## Starts the interface: the shell over the core, scaled to the chosen zoom.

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
	get_tree().quit()


func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST and not _closing:
		# Says yes by `close_wanted`, after asking where there is something to ask.
		shell.request_close()


## The engine may wait, when it ends, for the step of a world's build under way
## (up to half a minute): the window says it is closing, rather than looking
## frozen.
func _close() -> void:
	if _closing:
		return
	_closing = true
	if DisplayServer.get_name() != "headless":
		var cover := ColorRect.new()
		cover.color = Tokens.c("bg")
		cover.set_anchors_preset(Control.PRESET_FULL_RECT)
		var words := UI.label("Closing…", "H2")
		words.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		words.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		words.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		cover.add_child(words)
		cover.theme = shell.theme
		var above := CanvasLayer.new()
		above.layer = 100
		above.add_child(cover)
		# Not at once: the request is still being passed down the tree.
		add_child.call_deferred(above)
		for i in 2:
			await RenderingServer.frame_post_draw
	get_tree().quit()


func _zoom(factor: float) -> void:
	if not is_equal_approx(get_window().content_scale_factor, factor):
		get_window().content_scale_factor = factor
