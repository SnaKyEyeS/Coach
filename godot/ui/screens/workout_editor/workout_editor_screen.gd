extends Screen
## A workout made or changed by hand: its name and what it is for, its shape,
## its steps as a list and the fields of the chosen one. The draft is the
## core's; this draws it and sends what the hand did. It is updated in place,
## so that what is pulled or typed into stays under the hand. It is a dialog
## (`editor_dialog.gd`), not a page: it has no place in `Shell.SCREENS`.

## Below this width the fields stand under the list.
const NARROW := 1000
## The box that saving asks in: its width, and how far under "Save" it lies.
const QUESTION_WIDTH := 420
const QUESTION_GAP := 8.0

## The controls that stay while the draft changes.
var _name: LineEdit
var _description: LineEdit
var _tags: HBoxContainer
var _refused: Label
var _cancel: Button
var _save: Button
var _facts: Label
var _sentence: Label
var _head_problem: Label
var _shape: ShapeView
var _list_problem: Label
var _empty: Label
var _list: StepList
var _adds: HFlowContainer
var _fields: FieldsPanel
var _head: Control
## What saving asks, over the corner of the shape: it moves nothing.
var _question: PanelContainer
var _asked: Label
var _answers: Label
var _copy: Button
var _change_them: Button
var _built := ""
var _adding_tag := false
var _shown_tags: Array = []
## A draft has been shown: when it goes, so does the dialog.
var _had := false
## The rider is on his way out, the draft let go of.
var _leaving := false
## A pull that is on its way to the core, and the newest one that waits for it.
var _pulling := false
var _pull_next: Variant = null


func watched() -> Array[String]:
	return ["workout_editor"]


func layout_key() -> String:
	return "narrow" if size.x < NARROW else "wide"


func refresh() -> void:
	# A refresh that was asked for may come when the page has been left.
	if not is_inside_tree():
		_pending = false
		return
	if _built == layout_key() and is_instance_valid(_name):
		_pending = false
		_update()
		return
	_shown_tags = []
	super()
	_update()


## Escape lets go of what is held; then it is Cancel.
func escape() -> void:
	if _shape and _shape.is_pulling():
		_shape.give_up()
	elif _list and _list.is_carrying():
		_list.give_up()
	else:
		cancel()


## Delete removes the chosen step, as its "Remove" does, wherever the keyboard
## is but in a field, whose text the key then edits.
func handle_key(key: InputEventKey) -> bool:
	if key.keycode != KEY_DELETE or key.echo:
		return false
	var focus := get_viewport().gui_get_focus_owner()
	if focus is LineEdit or focus is TextEdit:
		return false
	var view := _view()
	if not view or not view.chosen or not view.chosen.step or not shell.is_ready_for_commands() \
			or _list.is_carrying() or _shape.is_pulling():
		return false
	for offer in view.chosen.offers:
		if offer.action == CoreTypes.Action.REMOVE and offer.refused_text == null:
			shell.carry_out(offer.command)
			return true
	return false


## Leaving with changes that are not saved asks once; without any, the draft is
## simply let go of.
func holds_back(then: Callable) -> bool:
	var view := _view()
	if _leaving or not view:
		return false
	if not view.is_changed:
		_leaving = true
		core.act("close_workout_editor")
		return false
	_ask(str(view.cancel.confirm_text), then)
	return true


func cancel() -> void:
	var view := _view()
	if not view:
		shell.close_editor()
	# Cancel, Escape, the cross and a click beside: the box goes first.
	elif view.question:
		shell.carry_out(view.question.dismiss.command)
	elif view.cancel.confirm_text != null:
		_ask(str(view.cancel.confirm_text), shell.close_editor)
	else:
		shell.carry_out(view.cancel.command)


func _view() -> CoreTypes.EditorView:
	var state := CoreTypes.workout_editor(core)
	return state.editor if state else null


func _ask(question: String, then: Callable) -> void:
	LeaveQuestion.ask(shell, question, func() -> void:
		_leaving = true
		var result: Dictionary = await core.act("close_workout_editor")
		if result.get("ok", false):
			then.call()
		else:
			_leaving = false)


## Saves, or keeps a copy, as the core offers it. That the workout was changed
## meanwhile is said on the page, where the copy is offered.
func _keep(command: Variant) -> void:
	var from := core
	var result: Dictionary = await from.send(command)
	var failure: Dictionary = result.get("failure", {})
	if not result.get("ok", false) and not str(failure.get("kind", "")) in ["conflict", "not_found"]:
		from.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))


## The dialog gives it its room: it stands in no page's column.
func _in_column(content: Control) -> Control:
	return content


func compose() -> Control:
	_built = layout_key()
	var wide := _built == "wide"
	_name = _line("Name", "name", 44, Tokens.size("title"))
	_name.name = "Name"
	_name.custom_minimum_size.x = 380
	_name.add_theme_font_override("font", Fonts.face("semibold"))
	_name.text_changed.connect(func(text: String) -> void: _change({"name": text}))
	_refused = _warning()
	_refused.name = "Refused"
	_cancel = UI.button("Cancel", "", cancel, 40)
	_cancel.name = "Cancel"
	_cancel.custom_minimum_size.x = 76
	_save = UI.button("Save", "Primary", func() -> void: _keep(_view().save.command), 40)
	_save.name = "Save"
	_save.custom_minimum_size.x = 96
	for button: Button in [_cancel, _save]:
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var close := UI.icon_button("×", "Close", cancel, 22)
	close.name = "Close"
	close.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var head := UI.hbox(8, [_name, UI.spacer(), _refused, _cancel, _save, close])
	_head = head
	_description = _line("Description", "description", 34, Tokens.size("body"))
	_description.name = "Description"
	_description.custom_minimum_size.x = 560 if wide else 360
	_description.text_changed.connect(func(text: String) -> void: _change({"description": text}))
	_tags = UI.hbox(8)
	_tags.name = "Tags"
	_facts = UI.label("", "Subtitle")
	_facts.name = "Facts"
	_sentence = UI.label("", "SmallMuted")
	_head_problem = _warning()
	var facts := UI.hbox(12, [_facts, _sentence, _head_problem])

	_shape = ShapeView.new()
	_shape.name = "Shape"
	_shape.changed.connect(_change)
	var shape := UI.panel("EditorShape", _shape)

	_list_problem = _warning()
	_empty = UI.label("", "Muted")
	_list = StepList.new()
	_list.name = "Steps"
	_list.changed.connect(_change)
	_list.menu_wanted.connect(_menu)
	_adds = UI.flow(8)
	_adds.name = "Adds"
	var list := UI.panel("EditorCard", UI.vbox(6,
		[_list_problem, _empty, _list, UI.expand_down(UI.spacer()), UI.rule(), _adds]))
	_fields = FieldsPanel.new(core)
	_fields.name = "Fields"
	_fields.wanted.connect(shell.carry_out)
	var fields := UI.panel("EditorCard", _fields)
	var body: BoxContainer
	if wide:
		body = UI.hbox(10, [UI.expand(list, 1.3), UI.expand(fields)])
		fields.custom_minimum_size.x = 510
	else:
		body = UI.vbox(10, [list, fields])
	UI.expand_down(body)

	var column := UI.vbox(6, [head, UI.hbox(12, [_description, _tags]), facts, shape, body])
	UI.expand_down(column)
	var scroll := UI.scroll(UI.expand_down(UI.margin(column, 8, 4)))
	scroll.set_meta("scroll_key", "workout_editor")
	# A plain control, so that the box lies over the page and takes no room in it.
	var page := Control.new()
	scroll.set_anchors_preset(Control.PRESET_FULL_RECT)
	page.add_child(scroll)
	page.add_child(_question_box())
	head.item_rect_changed.connect(_place_question)
	_save.item_rect_changed.connect(_place_question)
	page.resized.connect(_place_question)
	scroll.get_v_scroll_bar().value_changed.connect(func(_to: float) -> void: _place_question())
	return page


func _question_box() -> PanelContainer:
	_asked = UI.label("", "Subtitle")
	_asked.name = "Asked"
	_answers = UI.label("", "SmallMuted")
	for label: Label in [_asked, _answers]:
		label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_copy = UI.button("", "", func() -> void: _keep(_view().question.copy.command), 36)
	_copy.name = "Copy"
	_change_them = UI.button("", "Primary", func() -> void: _keep(_view().question.change.command), 36)
	_change_them.name = "ChangeThem"
	# It comes up under "Save": no press meant for that answers it.
	SafeAnswers.guard(_copy)
	SafeAnswers.guard(_change_them)
	var buttons := UI.hbox(8, [UI.spacer(), _copy, _change_them])
	_question = PanelContainer.new()
	_question.name = "Question"
	_question.theme_type_variation = "PopMenu"
	# A stop for Tab only while it has the keyboard, so that Tab goes on from it
	# (`Popover`) and it is no unseen stop otherwise.
	_question.focus_exited.connect(_question.set_focus_mode.bind(Control.FOCUS_NONE))
	_question.custom_minimum_size.x = QUESTION_WIDTH
	_question.visible = false
	_question.add_child(UI.margin(UI.vbox(8, [_asked, _answers, buttons]), 4, 4))
	_question.minimum_size_changed.connect(_place_question)
	return _question


## Under "Save", its right edge that of the head's row.
func _place_question() -> void:
	if not is_instance_valid(_question) or not _question.visible or not _question.is_inside_tree():
		return
	var page := _question.get_parent() as Control
	var high := _question.get_combined_minimum_size().y
	_question.size = Vector2(QUESTION_WIDTH, high)
	var at := Vector2(_head.get_global_rect().end.x - QUESTION_WIDTH,
		_save.get_global_rect().end.y + QUESTION_GAP)
	_question.global_position = at
	_question.position.x = clampf(_question.position.x, 0.0, maxf(0.0, page.size.x - QUESTION_WIDTH))


## The keyboard goes to the box, so that Tab goes on to its answers and Enter
## answers nothing unasked, and back to "Save" when the box goes.
func _show_question(question: CoreTypes.SaveQuestion, ready: bool) -> void:
	var was := _question.visible
	var focus := get_viewport().gui_get_focus_owner()
	var held := focus != null and (focus == _question or _question.is_ancestor_of(focus))
	_question.visible = question != null
	if question:
		_asked.text = question.title_text
		_answers.text = question.text
		_copy.text = question.copy.label
		_change_them.text = question.change.label
		for button: Button in [_copy, _change_them]:
			button.disabled = not ready
		_place_question.call_deferred()
		if not was and ready:
			_question.focus_mode = Control.FOCUS_ALL
			_question.grab_focus()
	elif held:
		_save.grab_focus()


func _line(placeholder: String, key: String, height: int, font_size: int) -> LineEdit:
	var line := LineEdit.new()
	line.placeholder_text = placeholder
	line.accessibility_name = placeholder
	line.custom_minimum_size.y = height
	line.add_theme_font_size_override("font_size", font_size)
	line.set_meta("focus_key", key)
	return line


static func _warning() -> Label:
	var label := UI.label("", "SmallMuted")
	label.add_theme_color_override("font_color", Tokens.c("warning"))
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return label


func _update() -> void:
	var view := _view()
	if not view:
		if _had and not _leaving:
			_had = false
			shell.close_editor.call_deferred()
		return
	var first := not _had
	_had = true
	var ready := shell.is_ready_for_commands()
	# What is being typed is newer than what the core has heard.
	for field: Array in [[_name, view.name], [_description, view.description]]:
		var line: LineEdit = field[0]
		line.editable = ready
		if not line.has_focus() and line.text != str(field[1]):
			line.text = field[1]
	if view.is_name_wrong:
		_name.add_theme_stylebox_override("normal", ThemeBuilder.pad(
			ThemeBuilder.box(Tokens.c("panel"), Tokens.c("warning"), 8, 2), 12, 8))
	else:
		_name.remove_theme_stylebox_override("normal")
	_say(_refused, view.overtaken_text if view.overtaken_text != null else view.save.refused_text)
	# What has only not been entered yet is no warning.
	_refused.add_theme_color_override("font_color", Tokens.c("muted" if view.is_incomplete else "warning"))
	_save.text = view.save.label
	_save.disabled = not ready or view.save.refused_text != null
	_cancel.disabled = not ready
	_facts.text = view.facts_text
	_sentence.text = view.sentence_text
	_say(_head_problem, view.head_problem_text)
	_show_tags(view.tags, ready)
	_shape.show_view(view, ready)
	_say(_list_problem, view.list_problem_text)
	_say(_empty, view.empty_text)
	var held_list := KeptFocus.mark(_list)
	_list.show_rows(view.rows, ready)
	# A row that went takes the keyboard to the chosen one.
	if held_list and not KeptFocus.give_back(_list, held_list) and view.chosen and _list.row_of(view.chosen.id):
		_list.row_of(view.chosen.id).grab_focus()
	_show_adds(view.adds, ready)
	_fields.show_chosen(view.chosen, ready)
	_show_question(view.question, ready)
	var focus := get_viewport().gui_get_focus_owner()
	if first and view.name.is_empty() and (focus == null or not is_ancestor_of(focus)):
		_name.grab_focus()


static func _say(label: Label, text: Variant) -> void:
	label.visible = text != null
	label.text = "" if text == null else str(text)


func _show_adds(adds: Array[CoreTypes.Offer], ready: bool) -> void:
	if _adds.get_child_count() == 0:
		var word := UI.label("Add", "SmallMuted")
		word.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		_adds.add_child(word)
		for offer in adds:
			var command: Variant = offer.command
			var button := UI.button(offer.label, "", func() -> void: shell.carry_out(command), 28)
			button.add_theme_font_size_override("font_size", Tokens.size("small"))
			button.set_meta("focus_key", "add " + offer.label)
			_adds.add_child(button)
	for button in _adds.get_children():
		if button is Button:
			(button as Button).disabled = not ready


func _show_tags(tags: Array, ready: bool) -> void:
	var said := [tags.duplicate(), ready, _adding_tag]
	if said == _shown_tags:
		return
	_shown_tags = said
	var held := KeptFocus.hold(_tags)
	UI.clear(_tags)
	for index in tags.size():
		var chip := UI.button("%s  ×" % tags[index], "Pill",
			func() -> void: _change({"remove_tag": index}), 28)
		chip.accessibility_name = "Remove the tag %s" % tags[index]
		chip.set_meta("focus_key", "tag %d" % index)
		chip.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		chip.disabled = not ready
		_tags.add_child(chip)
	if _adding_tag:
		var field := _line("Tag", "new tag", 30, Tokens.size("small"))
		field.name = "NewTag"
		field.custom_minimum_size.x = 160
		field.text_submitted.connect(func(_text: String) -> void: _add_tag(field))
		field.focus_exited.connect(_add_tag.bind(field))
		field.ready.connect(field.grab_focus)
		_tags.add_child(field)
	else:
		var add := UI.button("+ Tag", "Link", func() -> void:
			_adding_tag = true
			_show_tags(tags, ready), 28)
		add.name = "AddTag"
		add.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		add.disabled = not ready
		_tags.add_child(add)
	KeptFocus.give_back(_tags, held)


## Once for each time the field is up, and not while the page is taken down.
func _add_tag(field: LineEdit) -> void:
	if not _adding_tag or field.is_queued_for_deletion() or not field.is_inside_tree():
		return
	_adding_tag = false
	if not field.text.strip_edges().is_empty():
		_change({"add_tag": field.text})
	var view := _view()
	if view:
		_show_tags.call_deferred(view.tags, shell.is_ready_for_commands())


func _menu(offers: Array[CoreTypes.Offer], at: Vector2) -> void:
	var menu := OfferMenu.new(offers)
	menu.picked.connect(func(command: Variant) -> void:
		shell.close_popover()
		shell.carry_out(command))
	shell.open_menu(menu, at)


## Sends a change. While an edge is pulled, only the newest place waits for the
## one that is under way.
func _change(change: Variant) -> void:
	var is_pull: bool = change is Dictionary and change.has("drag")
	if is_pull and _pulling:
		_pull_next = change
		return
	if not is_pull and _pull_next != null:
		core.send(FieldsPanel.command(_pull_next))
		_pull_next = null
	if is_pull:
		_pulling = true
		core.send(FieldsPanel.command(change)).connect(_pulled, CONNECT_ONE_SHOT)
	else:
		shell.carry_out(FieldsPanel.command(change))


func _pulled(_result: Dictionary) -> void:
	_pulling = false
	if _pull_next != null:
		var next: Variant = _pull_next
		_pull_next = null
		_change(next)
