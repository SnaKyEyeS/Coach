class_name KeptFocus
## The keyboard's place while controls are made anew, or while a pop-up has the
## keyboard. It is the same control if that is still there, else the one with
## its `focus_key` meta: so every control that can have the keyboard on a page
## that is rebuilt carries one. `hold` before the old controls go (`mark` if
## they stay), then `give_back`.


## What had the keyboard, and what its field was in the middle of.
class Held:
	var node: WeakRef
	var key := ""
	var is_ring_shown := false
	## Of a field that is held: null or false of anything else.
	var is_line := false
	var is_editing := false
	var caret := 0
	var unsent: Variant = null


## What has the keyboard under `root`, or null.
static func mark(root: Node) -> Held:
	var focus := root.get_viewport().gui_get_focus_owner()
	if not focus or not root.is_ancestor_of(focus):
		return null
	var held := Held.new()
	held.node = weakref(focus)
	held.key = str(focus.get_meta("focus_key", ""))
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


## The place of the control with this key, for one that is to have the keyboard
## next whatever had it.
static func on(key: String, is_ring_shown: bool) -> Held:
	var held := Held.new()
	held.key = key
	held.is_ring_shown = is_ring_shown
	return held


## False if there is no such control under `root` any more.
static func give_back(root: Node, held: Held) -> bool:
	if not held:
		return false
	var node := _find(root, held)
	if not node:
		return false
	node.grab_focus(not held.is_ring_shown)
	var line := node as LineEdit
	if line and held.is_line:
		if held.unsent != null:
			(line.get_parent() as TextField).resume(held.unsent)
		line.caret_column = held.caret
		if not held.is_editing:
			line.unedit()
	return true


## The same control if it can still take the keyboard, else the first with its key.
static func _find(root: Node, held: Held) -> Control:
	var same: Variant = held.node.get_ref() if held.node else null
	if same != null and _can_take(same as Control):
		return same
	if held.key.is_empty():
		return null
	for node: Control in root.find_children("*", "Control", true, false):
		if str(node.get_meta("focus_key", "")) == held.key and _can_take(node):
			return node
	return null


static func _can_take(node: Control) -> bool:
	return node.is_inside_tree() and not node.is_queued_for_deletion() and node.is_visible_in_tree()


## Leaves a field that is being typed in, which gives what is in it as leaving
## it any other way does. The keyboard stays on it, so that Tab goes on from there.
static func leave_field(line: LineEdit) -> void:
	line.unedit()
	line.focus_exited.emit()
