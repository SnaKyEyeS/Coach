extends PanelContainer
## The conversation with the coach beside the calendar. Text streams into the
## last answer without remaking the rest.

signal closed

var _core: CoreProxy
var _chat: CoachChat
var _messages := VBoxContainer.new()
var _scroll := ScrollContainer.new()
var _input := LineEdit.new()
var _send: Button
var _shape := ""
var _texts: Array[RichTextLabel] = []


func _init(core: CoreProxy, chat: CoachChat) -> void:
	_core = core
	_chat = chat
	theme_type_variation = "SidePanel"
	var close := UI.icon_button("×", "Close the coach panel", func() -> void: closed.emit(), 20)
	var title := UI.expand(UI.label("Coach", "Subtitle"))
	var head := UI.margin(UI.hbox(8, [title, close]), 18, 8, 8, 8)

	_messages.add_theme_constant_override("separation", 14)
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var inner := UI.margin(_messages, 18, 18)
	inner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_scroll.add_child(inner)

	_input.theme_type_variation = "Message"
	_input.placeholder_text = "Ask your coach…"
	_input.custom_minimum_size = Vector2(80, 46)
	_input.text = chat.draft
	_input.set_meta("focus_key", "coach message")
	_input.text_changed.connect(func(text: String) -> void: chat.draft = text)
	_input.text_submitted.connect(func(_text: String) -> void: _submit())
	UI.expand(_input)
	_send = UI.button("→", "Primary", _submit, 46)
	_send.custom_minimum_size.x = 46
	_send.tooltip_text = "Send"
	_send.add_theme_font_size_override("font_size", 18)
	var row := UI.margin(UI.hbox(8, [_input, _send]), 12, 12)

	add_child(UI.vbox(0, [head, UI.rule(), _scroll, UI.rule(), row]))


func _ready() -> void:
	_chat.changed.connect(_update)
	_core.changed.connect(_on_area)
	_update()
	_input.grab_focus.call_deferred(true)
	_input.set_deferred("caret_column", _input.text.length())


func _exit_tree() -> void:
	if _chat.changed.is_connected(_update):
		_chat.changed.disconnect(_update)
		_core.changed.disconnect(_on_area)


func _on_area(area: String) -> void:
	if area == "proposals":
		_shape = ""
		_update()


func _submit() -> void:
	if _chat.is_busy or _input.text.strip_edges().is_empty():
		return
	var text := _input.text
	_input.clear()
	_chat.ask(text)


func _update() -> void:
	_send.disabled = _chat.is_busy or not _chat.is_available()
	var shape := "%d %s" % [_chat.turns.size(), _chat.is_busy]
	for turn in _chat.turns:
		for block in turn.get("blocks", []):
			shape += " %s%s" % [block.keys()[0], block.get("done", "")]
	if shape != _shape or _texts.is_empty():
		_shape = shape
		_rebuild()
	else:
		var last: Array = _chat.turns[-1].blocks
		if not last.is_empty() and last[-1].has("text"):
			_texts[-1].text = Markdown.to_bbcode(last[-1].text)
	_follow.call_deferred()


func _rebuild() -> void:
	UI.clear(_messages)
	_texts.clear()
	if not _chat.is_available():
		_messages.add_child(UI.paragraph("The coach is not connected to the interface yet.", "Muted"))
		return
	if _chat.turns.is_empty():
		_messages.add_child(UI.paragraph("Ask about your week, a ride or your plan.", "Muted"))
	var proposed := false
	for turn in _chat.turns:
		if turn.who == "rider":
			_messages.add_child(_bubble(turn.text))
			continue
		for block in turn.blocks:
			if block.has("text"):
				_messages.add_child(_answer(block.text))
			elif block.has("tool"):
				_messages.add_child(_tool(block))
			else:
				var card := _proposal(str(block.proposal))
				if card:
					proposed = true
					_messages.add_child(card)
	if _chat.is_busy and (_chat.turns[-1].blocks.is_empty()):
		_messages.add_child(UI.label("Thinking…", "SmallMuted"))
	if proposed:
		_messages.add_child(UI.paragraph("Nothing changes in your calendar until you apply it.", "SmallMuted"))


func _bubble(text: String) -> Control:
	var font := Fonts.face()
	var words := UI.paragraph(text, "", 1.45)
	var bubble := UI.panel("Bubble", words)
	# At most 85 % of the column, and no wider than the words.
	var widest := (COACH_TEXT_WIDTH - 28.0) * 0.85
	words.custom_minimum_size.x = ceilf(minf(widest, font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, 14).x + 1.0))
	words.size_flags_horizontal = Control.SIZE_FILL
	bubble.size_flags_horizontal = Control.SIZE_SHRINK_END
	return bubble


const COACH_TEXT_WIDTH := 372.0


func _answer(text: String) -> RichTextLabel:
	var rich := RichTextLabel.new()
	rich.bbcode_enabled = true
	rich.fit_content = true
	rich.scroll_active = false
	rich.selection_enabled = true
	rich.context_menu_enabled = true
	rich.focus_mode = Control.FOCUS_CLICK
	rich.text = Markdown.to_bbcode(text)
	_texts.append(rich)
	return rich


func _tool(block: Dictionary) -> Control:
	var dot := DeviceStatus.Dot.new(Tokens.c("good" if block.done else "accent"), not block.done, 7)
	var label := UI.label(block.label + ("" if block.done else "…"), "SmallMuted")
	return UI.hbox(8, [dot, label])


func _proposal(id: String) -> Control:
	var proposals := _core.object("proposals")
	for list in ["pending", "recent"]:
		for proposal in proposals.get(list, []):
			if str(proposal.id) == id:
				var card := ProposalCard.new(proposal)
				card.answered.connect(func(which: String, accept: bool) -> void:
					_core.act("accept" if accept else "decline",
						{"id": which} if accept else {"id": which, "note": ""}))
				return card
	return null


func _follow() -> void:
	if is_inside_tree():
		_scroll.scroll_vertical = int(_scroll.get_v_scroll_bar().max_value)
