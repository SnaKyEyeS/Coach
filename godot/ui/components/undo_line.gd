class_name UndoLine
extends MarginContainer
## What a move did, at the foot of the page, with the way to take it back. It
## goes by itself after a while.

signal undo_wanted(command: Variant)
signal gone

const STAYS_S := 8.0


## `moved` is the core's answer to a move.
func _init(moved: Dictionary) -> void:
	name = "UndoLine"
	size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	size_flags_vertical = Control.SIZE_SHRINK_END
	add_theme_constant_override("margin_left", 24)
	add_theme_constant_override("margin_bottom", 8)
	var words := UI.label(str(moved.text), "Small")
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var undo := UI.button(str(moved.undo.label), "Link",
		func() -> void: undo_wanted.emit(moved.undo.command), 28)
	undo.name = "Undo"
	var box := PanelContainer.new()
	box.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Tokens.c("card_head"), Tokens.c("line_strong"), 6), 12, 6))
	box.add_child(UI.hbox(16, [words, undo]))
	add_child(box)
	var timer := Timer.new()
	timer.wait_time = STAYS_S
	timer.one_shot = true
	timer.autostart = true
	timer.timeout.connect(func() -> void: gone.emit())
	add_child(timer)
