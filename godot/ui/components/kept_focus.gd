class_name KeptFocus
## The keyboard's place while controls are made anew, or while a pop-up has the
## keyboard. It is the same control if that is still there, else the one with
## its `focus_key` meta: so every control that can have the keyboard on a page
## that is rebuilt carries one. `hold` before the old controls go (`mark` if
## they stay), then `give_back`.
##
## A control whose one key stands for one thing after another says which in its
## `deed` meta. A place that the pointer left, unseen, is not given to a control
## that does something else: Enter would undo the click. One that the keyboard
## took, with its ring, is.
##
## And what Escape does in a text field, the same everywhere. A short one (a
## name, a number, a setting: what a field is unless said otherwise) gives up
## what was typed: it has again what it had when it took the keyboard, and
## nothing is sent. A note keeps it (`as_note`), and gives it as any leaving
## does. Either way the typing ends and the keyboard's place stays on the field,
## so that Tab goes on from there and the next Escape is the pop-up's or page's.

## The metas of a field: what it had when it took the keyboard, that it is a
## note, and who else is to hear that what was typed is given up.
const BEFORE := "before_typing"
const NOTE := "is_note"
const GIVEN_UP := "given_up"


## What had the keyboard, and what its field was in the middle of.
class Held:
	var node: WeakRef
	var key := ""
	var deed := ""
	var is_ring_shown := false
	## Of a field that is held: null or false of anything else.
	var is_line := false
	var is_editing := false
	var caret := 0
	## The caret's line, in a field of several.
	var row := -1
	var unsent: Variant = null
	## What the field had before what is in it was typed; null if nothing was.
	var before: Variant = null


## What has the keyboard under `root`, or null.
static func mark(root: Node) -> Held:
	var focus := root.get_viewport().gui_get_focus_owner()
	if not focus or not root.is_ancestor_of(focus):
		return null
	var held := Held.new()
	held.node = weakref(focus)
	held.key = str(focus.get_meta("focus_key", ""))
	held.deed = str(focus.get_meta("deed", ""))
	# A ring that the pointer left unseen stays unseen.
	held.is_ring_shown = focus.has_focus(true)
	return held


## `mark`, with what a field is in the middle of. For controls about to go: a
## `TextField` then keeps what is typed for its successor.
static func hold(root: Node) -> Held:
	var held := mark(root)
	if not held:
		return null
	var area := root.get_viewport().gui_get_focus_owner() as GrowingField
	if area:
		held.row = area.get_caret_line()
		held.caret = area.get_caret_column()
	var line := root.get_viewport().gui_get_focus_owner() as LineEdit
	if line:
		held.is_line = true
		held.is_editing = line.is_editing()
		held.caret = line.caret_column
		if line.text != str(line.get_meta(BEFORE, line.text)):
			held.before = line.get_meta(BEFORE)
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
	if not node or not held.is_ring_shown and str(node.get_meta("deed", "")) != held.deed:
		return false
	node.grab_focus(not held.is_ring_shown)
	var area := node as GrowingField
	if area and held.row >= 0:
		area.set_caret_line(held.row)
		area.set_caret_column(held.caret)
	var line := node as LineEdit
	if line and held.is_line:
		if held.unsent != null:
			(line.get_parent() as TextField).resume(held.unsent)
		if held.before != null:
			line.set_meta(BEFORE, held.before)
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


## A field of long free text: Escape keeps what was typed in it.
static func as_note(line: LineEdit) -> void:
	line.set_meta(NOTE, true)


## Calls `then` when Escape has given up what was typed in this field, for one
## who goes by more than the field's text.
static func when_given_up(line: LineEdit, then: Callable) -> void:
	line.set_meta(GIVEN_UP, then)


## To be told of every control that takes the keyboard: a field then remembers
## what it has, at that moment and each time typing starts in it again.
static func took_keyboard(control: Control) -> void:
	var line := control as LineEdit
	if not line:
		return
	if not line.has_meta(BEFORE):
		line.editing_toggled.connect(func(is_on: bool) -> void:
			if is_on:
				line.set_meta(BEFORE, line.text))
	line.set_meta(BEFORE, line.text)


## Escape in a field that is being typed in.
static func leave_field(line: LineEdit) -> void:
	line.unedit()
	if line.has_meta(NOTE):
		line.focus_exited.emit()
		return
	var before := str(line.get_meta(BEFORE, line.text))
	if line.text != before:
		if line.get_parent() is TextField:
			(line.get_parent() as TextField).take_back(before)
		else:
			line.text = before
		# Whoever keeps a draft of it hears of it as of typing.
		line.text_changed.emit(before)
	if line.has_meta(GIVEN_UP):
		(line.get_meta(GIVEN_UP) as Callable).call()
