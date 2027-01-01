extends RefCounted
## The pop-up of a past ride for a page that does not keep one itself: asks for
## the ride, fills the pop-up as the core answers, and lets it go when closed.

const SessionPopover := preload("res://ui/components/session_popover.gd")


static func open(shell: Shell, core: CoreProxy, id: String) -> void:
	core.act("open_ride", {"id": id})
	var layer := SessionPopover.popover(core.object("review"), id)
	var follow := func(area: String) -> void:
		if area == "review":
			SessionPopover.renew(layer, core.object("review"))
			_connect(shell, core, layer)
	core.changed.connect(follow)
	layer.closed.connect(func() -> void:
		core.changed.disconnect(follow)
		core.act("close_ride"))
	shell.open_popover(layer)
	_connect(shell, core, layer)


## Wires the content that is up, once: it is made anew as the core says more.
static func _connect(shell: Shell, core: CoreProxy, layer: Popover) -> void:
	var body := layer.find_child("Session", true, false) as SessionPopover
	if not body or body.close_wanted.is_connected(shell.close_popover):
		return
	UI.asks_coach(body.find_child("AskCoach", true, false) as Button, core.object("system"))
	body.close_wanted.connect(shell.close_popover)
	body.freed_up.connect(func() -> void:
		SessionPopover.renew(layer, core.object("review"))
		_connect(shell, core, layer))
	body.command_wanted.connect(shell.carry_out)
	body.name_wanted.connect(func(command: Variant, answered: Callable) -> void:
		_name(core, command, answered))
	body.again_wanted.connect(func(command: Variant) -> void:
		shell.close_popover()
		shell.prepare(command))
	body.open_wanted.connect(func(url: String) -> void: shell.open_outside.call(url))
	body.coach_wanted.connect(func() -> void:
		# The pop-up lies over the pane, so it goes; the coach is told of the ride.
		var about := {"page": "ride", "id": str(core.object("review").open.id)}
		shell.close_popover()
		shell.ask_coach(about))
	body.coach_command.connect(shell.coach_command)


## Static, so that an answer after the pop-up has gone is still said.
static func _name(core: CoreProxy, command: Variant, answered: Callable) -> void:
	var result: Dictionary = await core.send(command)
	var failure: Dictionary = result.get("failure", {})
	var why := "" if result.get("ok", false) else str(failure.get("message", CoreProxy.REFUSED))
	if answered.is_valid():
		answered.call(why)
	elif why:
		core.failed.emit(why)
