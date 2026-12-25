class_name KeptFocus
## The keyboard's place while controls are made anew. It is found again by the
## control's `focus_key` meta, so every control that can have the keyboard on a
## page that is rebuilt carries one. `hold` before the old controls go, then
## `give_back` once the new ones are in the tree.


## What had the keyboard, and what its field was in the middle of.
class Held:
	var key := ""
	var is_ring_shown := false
	## Of a field that is held: null or false of anything else.
	var is_line := false
	var is_editing := false
	var caret := 0
	var unsent: Variant = null


## What has the keyboard under `root`; null if nothing that can be found again.
static func mark(root: Node) -> Held:
	var focus := root.get_viewport().gui_get_focus_owner()
	if not focus or not root.is_ancestor_of(focus) or str(focus.get_meta("focus_key", "")).is_empty():
		return null
	var held := Held.new()
	held.key = str(focus.get_meta("focus_key"))
	# A ring that the pointer left unseen stays unseen.
	held.is_ring_shown = focus.has_focus(true)
	return held


## `mark`, with what a field is in the middle of. For controls about to go: a
## `TextField` then keeps what is typed for its successor.
static func hold(root: Node) -> Held:
	var held := mark(root)
	if not held:
		return null
	var line := root.get_viewport().gui_get_focus_owner() as LineEdit
	if line:
		held.is_line = true
		held.is_editing = line.is_editing()
		held.caret = line.caret_column
		if line.get_parent() is TextField:
			held.unsent = (line.get_parent() as TextField).hold()
	return held


## False if there is no such control under `root` any more.
static func give_back(root: Node, held: Held) -> bool:
	if not held:
		return false
	for node: Control in root.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) != held.key:
			continue
		node.grab_focus(not held.is_ring_shown)
		var line := node as LineEdit
		if line and held.is_line:
			if held.unsent != null:
				(line.get_parent() as TextField).resume(held.unsent)
			line.caret_column = held.caret
			if not held.is_editing:
				line.unedit()
		return true
	return false


## Leaves a field that is being typed in, which gives what is in it as leaving
## it any other way does. The keyboard stays on it, so that Tab goes on from there.
static func leave_field(line: LineEdit) -> void:
	line.unedit()
	line.focus_exited.emit()
