extends SceneTree
## Builds each world once and asks both of it: that the road is carried
## (check_support.gd), and that no landmark's moving part is over it and each is
## where the ride's moment says (check_movers.gd). Each says in its head what it looks for.
##
## Exit code 0: both hold everywhere. 1: one does not. Headless is enough:
## nix develop -c godot --headless --path harness -s tools/check_worlds.gd [-- world...]
## (all worlds when none is named).

const Built := preload("built.gd")
const Support := preload("check_support.gd")
const Movers := preload("check_movers.gd")


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	var ids: Array = args if args else Array(World.ids())
	var stretches := 0
	var parts := 0
	var torrents := 0
	for id: String in ids:
		var built := Built.new(id)
		# The road first: looking for movers turns and moves the world.
		stretches += Support.new().check(built, id)
		torrents += Support.new().crossings(built.route, id)
		parts += Movers.new().check(built, id)
		built.discard()
	print("%d worlds: %d stretches of road not carried, %d torrents off their place, %d faults of moving parts"
		% [ids.size(), stretches, torrents, parts])
	quit(1 if stretches or torrents or parts else 0)
