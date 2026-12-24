extends Node
## Opens one world, leaves it, opens another and ends the engine, to see that it
## ends at once and leaves nothing behind: see `tests/worlds_exit.sh`. It needs
## something to draw with.
##
## `-- --at=ready` ends once the second world is drawn; `--at=building` while it
## is still being made.

const FIRST := "larch_climb"
const SECOND := "hairpins"


func _ready() -> void:
	var building := "--at=building" in OS.get_cmdline_user_args()
	if not WorldSlot.can_draw():
		print("worlds_exit: nothing to draw with")
		get_tree().quit(2)
		return
	var slot := WorldSlot.new()
	add_child(slot)
	slot.show_world(FIRST, FIRST)
	await slot.settled
	print("worlds_exit: first drawn")
	slot.release()
	await get_tree().process_frame
	slot.show_world(SECOND, SECOND)
	if building:
		await get_tree().create_timer(1.5).timeout
	else:
		await slot.settled
	print("worlds_exit: ending")
	get_tree().quit()
