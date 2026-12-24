extends Node
## Starts the interface: the shell over the core, scaled to the chosen zoom.

var shell: Shell


func _ready() -> void:
	var core: CoreProxy = get_node("/root/Core")
	shell = Shell.new(core, CoachChat.new(core))
	shell.zoom_wanted.connect(_zoom)
	add_child(shell)
	# Idle screens draw only on change; sleeping longer between looks at the
	# input costs little delay and less power (changed by the ride screen).
	OS.low_processor_usage_mode = true
	OS.low_processor_usage_mode_sleep_usec = 16000
	var tools := OS.get_cmdline_user_args()
	for argument in tools:
		if argument.begins_with("--measure="):
			add_child(load("res://ui/dev/measure.gd").new(shell, argument.trim_prefix("--measure=")))


func _zoom(factor: float) -> void:
	if not is_equal_approx(get_window().content_scale_factor, factor):
		get_window().content_scale_factor = factor
