extends Screen
## Between "Start" and the ride: the world is built, with its progress, and only
## then is the core asked to start, so that the clock, the recording and a race's
## countdown begin in a world that is there. Going back starts nothing. A world
## that cannot be built does not hold the ride up: its place says so.

var _asked := false


func page_width() -> String:
	return "fill"


func compose() -> Control:
	# Only `Shell.start_ride` comes here, with the world to build.
	if not args.has("world"):
		return Control.new()
	var world := shell.world_for(str(args.world), str(args.name),
		Format.text(core.object("worlds"), "quality"))
	if args.get("race", false):
		world.expect_riders()
	if not world.settled.is_connected(_start):
		world.settled.connect(_start)
	if world.is_settled():
		_start.call_deferred()
	var back := UI.button("Back", "", escape, Tokens.TARGET_MAIN)
	back.name = "Back"
	back.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	var box := UI.vbox(0, [back])
	box.alignment = BoxContainer.ALIGNMENT_END
	return UI.margin(box, 24, 24, 24, 48)


func escape() -> void:
	shell.go("start")


func _start() -> void:
	if _asked or shell.screen != self:
		return
	_asked = true
	var result: Dictionary = await core.act("start_ride")
	# The page before the ride says why it did not start.
	if not result.get("ok", false) and is_inside_tree():
		shell.go("start")
