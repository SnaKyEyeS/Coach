extends RefCounted
## The pop-up of a planned session, with what the core offers for it: the same
## wherever its card is drawn.

const PlannedPopover := preload("res://ui/screens/home/planned_popover.gd")


## `date` is the day the card stands on.
static func open(shell: Shell, core: CoreProxy, card: Dictionary, date: String) -> void:
	var body := PlannedPopover.new(card, date, core.object("calendar"))
	var layer := Popover.new(body, 640.0)
	body.close_wanted.connect(shell.close_popover)
	body.ride_wanted.connect(func(session: String) -> void:
		shell.close_popover()
		shell.prepare_ride({"session": session}))
	body.command_wanted.connect(func(name_: String, arguments: Dictionary) -> void:
		shell.close_popover()
		core.act(name_, arguments))
	shell.open_popover(layer)
