class_name CoachNotesView
extends ScrollContainer
## The drawer's page of what the coach keeps in mind: its notes, the latest
## first, each with its day. The rider changes or deletes them.

signal command_wanted(command: Variant)
## A menu to hang under `corner`, and its end.
signal menu_wanted(content: Control, corner: Vector2)
signal menu_done

const INTRO := "What your coach keeps in mind. Yours to change."
const EMPTY := "Nothing yet. Your coach notes what you decide together."

var _core: CoreProxy
var _list := VBoxContainer.new()
var _shape := ""
## The note being changed, what stands in its field and what edits it.
var _editing := ""
var _draft := ""
## Stays as long as the note is being changed, with its caret and selection.
var _edited: Control
## The notes whose further paragraphs show.
var _unfolded := {}


func _init(core: CoreProxy) -> void:
	_core = core
	name = "Notes"
	horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	size_flags_vertical = Control.SIZE_EXPAND_FILL
	_list.add_theme_constant_override("separation", 10)
	var inner := UI.margin(_list, 18, 18)
	inner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	add_child(inner)
	ShownRings.on(self)


## Brings it up to the core; the keyboard stays where it was if that is still
## there.
func refresh() -> void:
	var state := _core.object("coach_notes")
	var shape := str([state, _editing, _unfolded])
	if shape == _shape:
		return
	_shape = shape
	var held := KeptFocus.hold(self)
	var notes: Array = state.get("notes", [])
	var is_edited := notes.any(func(note: Dictionary) -> bool: return str(note.id) == _editing)
	if _edited and (not is_edited or str(_edited.get_meta("note")) != _editing):
		_edited = null
	for child in _list.get_children():
		if child != _edited:
			_list.remove_child(child)
			child.queue_free()
	if notes.is_empty():
		if not state.is_empty():
			_list.add_child(UI.paragraph(EMPTY, "Muted"))
	else:
		_list.add_child(UI.paragraph(INTRO, "Muted"))
		for note: Dictionary in notes:
			_list.add_child(UI.rule())
			if str(note.id) != _editing:
				_list.add_child(_note(note))
			elif _edited:
				# Never out of the tree: it would lose the keyboard.
				_list.move_child(_edited, -1)
			else:
				_edited = _editor(note)
				_edited.set_meta("note", _editing)
				_list.add_child(_edited)
		if state.get("older_text") != null:
			_list.add_child(UI.rule())
			_list.add_child(UI.paragraph(str(state.older_text), "SmallMuted"))
	KeptFocus.give_back(self, held)


## Made anew in the colours of the theme.
func restyle() -> void:
	_shape = ""


## Takes the keyboard out of the field of a note being changed, keeping what is
## in it; false if it was not there.
func leave_field() -> bool:
	var field := get_viewport().gui_get_focus_owner() as TextEdit
	if not field or not is_ancestor_of(field):
		return false
	(find_child("Save", true, false) as Control).grab_focus()
	return true


func _note(note: Dictionary) -> Control:
	var id := str(note.id)
	var parts := str(note.text).strip_edges().split("\n\n", false)
	var words := UI.vbox(4, [UI.caps(str(note.heading_text)),
		UI.paragraph(parts[0].strip_edges() if parts.size() > 0 else "", "", 1.45)])
	if parts.size() > 1:
		if _unfolded.has(id):
			for i in range(1, parts.size()):
				words.add_child(UI.paragraph(parts[i].strip_edges(), "Muted", 1.45))
		var fold := UI.button("Less" if _unfolded.has(id) else "More", "Link", func() -> void:
			if not _unfolded.erase(id):
				_unfolded[id] = true
			refresh(), 24)
		fold.set_meta("focus_key", "fold " + id)
		fold.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		for state in ["normal", "hover", "pressed"]:
			fold.add_theme_stylebox_override(state, StyleBoxEmpty.new())
		words.add_child(fold)
	var more := SignButton.new(24)
	more.set_meta("focus_key", "note " + id)
	more.tooltip_text = "Edit or delete"
	more.accessibility_name = "More"
	more.custom_minimum_size.x = 30
	more.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	more.pressed.connect(func() -> void: _menu(more, note))
	return UI.hbox(8, [UI.expand(words), more])


func _menu(more: Button, note: Dictionary) -> void:
	var offers: Array[CoreTypes.Offer] = []
	for one: Dictionary in note.get("offers", []):
		var offer: Dictionary = one.duplicate()
		# The text is to be asked for, which is done here.
		if offer.action == CoreTypes.Action.EDIT:
			offer.command = {"edit_here": str(note.id)}
		offers.append(CoreTypes.Offer.new(offer))
	var menu := OfferMenu.new(offers)
	menu.picked.connect(func(command: Variant) -> void:
		menu_done.emit()
		if command is Dictionary and (command as Dictionary).has("edit_here"):
			_edit(note)
		else:
			command_wanted.emit(command))
	var at := more.get_global_rect()
	menu_wanted.emit(menu, Vector2(at.end.x, at.end.y))


func _edit(note: Dictionary) -> void:
	_editing = str(note.id)
	_draft = str(note.text)
	refresh()
	# The menu gives the keyboard back first.
	_focus_field.call_deferred()


func _focus_field() -> void:
	var field := find_child("Field", true, false) as TextEdit
	if field and is_visible_in_tree():
		field.grab_focus()
		field.set_caret_line(field.get_line_count() - 1)
		field.set_caret_column(field.get_line(field.get_caret_line()).length())


func _stop_editing() -> void:
	var id := _editing
	_editing = ""
	_draft = ""
	refresh()
	for node: Control in find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == "note " + id:
			node.grab_focus(true)


func _editor(note: Dictionary) -> Control:
	var id := str(note.id)
	var field := TextEdit.new()
	field.name = "Field"
	field.text = _draft
	field.wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	field.scroll_fit_content_height = true
	field.custom_minimum_size = Vector2(80, 60)
	field.set_meta("focus_key", "note field " + id)
	var save := UI.button("Save", "Primary", func() -> void:
		command_wanted.emit({"edit_log_entry": {"id": id, "text": _draft.strip_edges()}})
		_stop_editing(), 32)
	save.name = "Save"
	save.set_meta("focus_key", "note save " + id)
	save.disabled = _draft.strip_edges().is_empty()
	var cancel := UI.button("Cancel", "", _stop_editing, 32)
	cancel.set_meta("focus_key", "note cancel " + id)
	field.text_changed.connect(func() -> void:
		_draft = field.text
		save.disabled = _draft.strip_edges().is_empty())
	# Tab goes on, as from any field.
	field.gui_input.connect(func(event: InputEvent) -> void:
		var next: Control = null
		if event.is_action_pressed("ui_focus_next", true, true):
			next = field.find_next_valid_focus()
		elif event.is_action_pressed("ui_focus_prev", true, true):
			next = field.find_prev_valid_focus()
		if next:
			field.accept_event()
			next.grab_focus())
	return UI.vbox(8, [UI.caps(str(note.heading_text)), field, UI.hbox(8, [save, cancel])])
