extends RefCounted
## The pop-up of a planned session, with what the core offers for it: the same
## wherever its card is drawn.

const PlannedPopover := preload("res://ui/components/planned_popover.gd")


static func open(shell: Shell, card: Dictionary) -> void:
	var body := PlannedPopover.new(card, false, shell.difference_of(str(card.session)))
	var layer := Popover.new(body, 640.0)
	body.close_wanted.connect(shell.close_popover)
	wire(shell, body)
	shell.open_popover(layer)


## Does what the buttons of a `PlannedPopover` ask for, and closes the pop-up.
static func wire(shell: Shell, body: PlannedPopover) -> void:
	body.ride_wanted.connect(func(session: String) -> void:
		shell.close_popover()
		shell.prepare_ride({"session": session}))
	body.difference_wanted.connect(shell.open_differences)
	body.command_wanted.connect(func(name_: String, arguments: Dictionary) -> void:
		shell.close_popover()
		shell.carry_out({name_: arguments}))
