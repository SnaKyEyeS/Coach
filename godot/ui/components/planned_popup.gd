extends RefCounted
## The pop-up of a planned session, with what the core offers for it: the same
## wherever its card is drawn.

const PlannedPopover := preload("res://ui/components/planned_popover.gd")


## `date` is the day the card stands on. Opened from a plan's week, `in_plan`
## has the `plan` and the `session`: "Move" then moves it in the plan, as
## dragging does there.
static func open(shell: Shell, core: CoreProxy, card: Dictionary, date: String, in_plan := {}) -> void:
	var body := PlannedPopover.new(card, date, core.object("calendar"), in_plan)
	var layer := Popover.new(body, 640.0)
	body.close_wanted.connect(shell.close_popover)
	body.ride_wanted.connect(func(session: String) -> void:
		shell.close_popover()
		shell.prepare_ride({"session": session}))
	body.command_wanted.connect(func(name_: String, arguments: Dictionary) -> void:
		shell.close_popover()
		shell.carry_out({name_: arguments}))
	shell.open_popover(layer)
