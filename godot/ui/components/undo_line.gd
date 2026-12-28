class_name UndoLine
extends HBoxContainer
## Where a plan's week says what a move did, with the way to take it back: empty
## until there is something to say. It holds its height, so that nothing moves
## when the line comes or goes, and it lies over nothing. Other screens have it
## said in the bar at the foot (`Shell`).

const HEIGHT := 26.0

var _shell: Shell


func _init(shell: Shell) -> void:
	_shell = shell
	name = "UndoLine"
	custom_minimum_size.y = HEIGHT
	size_flags_vertical = Control.SIZE_SHRINK_CENTER
	shell.moved_changed.connect(_say)
	_say()


func _exit_tree() -> void:
	_shell.moved_changed.disconnect(_say)


func _say() -> void:
	# Hidden and freed later: a screen that is leaving sends its last command then.
	for child: Control in get_children():
		child.hide()
		child.queue_free()
	var moved := _shell.moved
	if moved.is_empty():
		return
	var words := UI.label(str(moved.text), "Small")
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var undo := UI.button(str(moved.undo.label), "Link",
		func() -> void: _shell.carry_out(moved.undo.command), HEIGHT - 4)
	undo.name = "Undo"
	var box := PanelContainer.new()
	box.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Tokens.c("card_head"), Tokens.c("line_strong"), 6), 10, 1))
	box.add_child(UI.hbox(12, [words, undo]))
	add_child(box)
