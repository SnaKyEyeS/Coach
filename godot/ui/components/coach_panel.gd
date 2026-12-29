class_name CoachPanel
extends PanelContainer
## The conversation with the coach, in the drawer over whichever page is shown.
## There is one of it for as long as the window is, so what is typed and how far
## it is scrolled stay. Text streams into the last answer without remaking the
## rest; while it is not shown it follows nothing.
##
## Its head names three pages: the conversation ("talk"), the earlier ones and
## the coach's notes.

signal closed
## Another of the three pages is shown.
signal view_changed
## A menu to hang under `corner`, its end, and a command of the core's to carry
## out.
signal menu_wanted(content: Control, corner: Vector2)
signal menu_done
signal command_wanted(command: Variant)

const VIEWS := [["talk", "Coach"], ["earlier", "Earlier"], ["notes", "Notes"]]

const COACH_TEXT_WIDTH := 372.0
## The height of a suggestion.
const CHIP := 30
## Where Anthropic says how to install and sign in (not checked from here).
const HELP := "https://docs.claude.com/en/docs/claude-code/setup"
## Remedies after which sending the same again makes sense.
## Kinds of trouble for which the core offers nothing to press, only time.
const PASSES := ["usage_limit", "busy"]
## Kinds that are faults of the app: nothing the rider can do.
const FAULTS := ["not_isolated", "storage"]
## What the rider can do where the app has no action for it.
const ACCOUNT_BY_HAND := "Check your Claude plan and billing in a web browser."
const FAULT_SAID := "A fault in the app: nothing to do here."

## Which of the three pages is shown. It stays while the drawer is closed.
var view := "talk"

var _core: CoreProxy
var _chat: CoachChat
var _messages := VBoxContainer.new()
var _scroll := ScrollContainer.new()
var _field := LineEdit.new()
var _send: Button
var _stop: Button
var _new: Button
## What may be asked, above the field.
var _chips := HFlowContainer.new()
var _chips_shown := ""
## Where the head names the pages.
var _names := MarginContainer.new()
var _earlier: CoachEarlier
var _notes: CoachNotesView
## The rule and the row under the conversation.
var _under: Array[Control] = []
## Where the thread is held while a card changes its foot, or -1.
var _pinned := -1.0
var _shape := ""
var _streaming: RichTextLabel
## Whether the end of the conversation is shown, and is to stay shown.
var _at_end := true


func _init(core: CoreProxy, chat: CoachChat) -> void:
	_core = core
	_chat = chat
	theme_type_variation = "SidePanel"
	var close := UI.icon_button("×", "Close the coach panel", func() -> void: closed.emit(), 20)
	UI.expand(_names)
	_names.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_draw_names()
	_new = UI.button("New", "Pill", _begin_anew)
	_new.tooltip_text = "Start a new conversation"
	_new.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var head := UI.margin(UI.hbox(8, [_names, _new, close]), 18, 8, 8, 8)

	_messages.add_theme_constant_override("separation", 14)
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var inner := UI.margin(_messages, 18, 18)
	inner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_scroll.add_child(inner)
	var bar := _scroll.get_v_scroll_bar()
	bar.changed.connect(func() -> void:
		if _pinned >= 0.0:
			bar.value = _pinned
		elif _at_end:
			bar.value = bar.max_value)
	bar.value_changed.connect(func(value: float) -> void: _at_end = value >= bar.max_value - bar.page - 8.0)

	_field.theme_type_variation = "Message"
	_field.placeholder_text = "Ask your coach…"
	_field.custom_minimum_size = Vector2(80, Tokens.TARGET_LARGE)
	_field.text = chat.draft
	_field.set_meta("focus_key", "coach message")
	KeptFocus.as_note(_field)
	# It has the keyboard as the panel opens and keeps its draft: Escape is for
	# the panel.
	_field.set_meta("escape_passes", true)
	# The words after Enter are for the coach too.
	_field.keep_editing_on_text_submit = true
	_field.text_changed.connect(func(text: String) -> void: chat.draft = text)
	_field.text_submitted.connect(func(_text: String) -> void: _submit())
	UI.expand(_field)
	_send = UI.button("→", "Primary", _submit, Tokens.TARGET_LARGE)
	_send.custom_minimum_size.x = Tokens.TARGET_LARGE
	_send.tooltip_text = "Send"
	_send.add_theme_font_size_override("font_size", 18)
	_stop = UI.button("Stop", "", func() -> void: _chat.stop(), Tokens.TARGET_LARGE)
	_stop.tooltip_text = "Stop the answer"
	_chips.add_theme_constant_override("h_separation", 8)
	_chips.add_theme_constant_override("v_separation", 8)
	var row := UI.margin(UI.vbox(10, [_chips, UI.hbox(8, [_field, _send, _stop])]), 12, 12)

	_earlier = CoachEarlier.new(chat)
	_earlier.chosen.connect(func(id: String) -> void:
		_chat.open(id)
		show_view("talk")
		_field.grab_focus(true))
	_earlier.new_wanted.connect(func() -> void:
		_begin_anew()
		_field.grab_focus(true))
	_earlier.delete_wanted.connect(func(id: String) -> void: _chat.delete(id))
	_notes = CoachNotesView.new(core)
	_notes.command_wanted.connect(func(command: Variant) -> void: command_wanted.emit(command))
	for page: Variant in [_earlier, _notes]:
		page.menu_wanted.connect(func(content: Control, corner: Vector2) -> void:
			menu_wanted.emit(content, corner))
		page.menu_done.connect(func() -> void: menu_done.emit())
		page.visible = false
	_under = [UI.rule(), row]
	add_child(UI.vbox(0, [head, UI.rule(), _scroll, _under[0], row, _earlier, _notes]))


func _ready() -> void:
	_chat.changed.connect(_update)
	_core.changed.connect(_on_area)
	_core.connection_changed.connect(func(_status: String) -> void: _update())
	visibility_changed.connect(_update)


func _on_area(area: String) -> void:
	if area == "coach_notes" and view == "notes":
		_update()


## Shows one of the three pages.
func show_view(to: String) -> void:
	if to == view:
		return
	view = to
	_draw_names()
	if to == "earlier":
		_chat.list_conversations()
	_update()
	view_changed.emit()


func _draw_names() -> void:
	var held: KeptFocus.Held = KeptFocus.hold(_names) if is_inside_tree() else null
	UI.clear(_names)
	var names := TitleSwitch.new(VIEWS, view, "subtitle", 16)
	names.chosen.connect(show_view)
	_names.add_child(names)
	KeptFocus.give_back(_names, held)


func _begin_anew() -> void:
	_chat.start_anew()
	show_view("talk")


func _exit_tree() -> void:
	if _chat.changed.is_connected(_update):
		_chat.changed.disconnect(_update)


## The rider has asked for it: it looks whether the coach can be talked to, shows
## what is to be sent and takes the keyboard.
func opened() -> void:
	_field.text = _chat.draft
	_chat.check()
	if view == "earlier":
		_chat.list_conversations()
	_update()
	_focus_first.call_deferred()
	_field.set_deferred("caret_column", _field.text.length())


## The conversation has its field take the keyboard; the other pages their name
## in the head.
func _focus_first() -> void:
	if not is_visible_in_tree():
		return
	if view == "talk":
		_field.grab_focus(true)
		return
	for button: Button in _names.find_children("*", "Button", true, false):
		if str(button.get_meta("focus_key", "")) == "title " + view:
			button.grab_focus(true)


## Made anew in the colours of the theme.
func restyle() -> void:
	_shape = ""
	_earlier.restyle()
	_notes.restyle()
	_update()


func _submit() -> void:
	# What cannot be sent now stays where it is.
	if not _send.disabled and _chat.ask(_field.text):
		_field.clear()


## Brings it up to the chat. A button of its own that has the keyboard may go
## with this, or be made anew: the field then has it, so that Escape and typed
## letters stay the drawer's.
func _update() -> void:
	if not is_visible_in_tree():
		return
	var focus := get_viewport().gui_get_focus_owner()
	var had_keyboard := focus != null and is_ancestor_of(focus)
	_scroll.visible = view == "talk"
	for one in _under:
		one.visible = view == "talk"
	_earlier.visible = view == "earlier"
	_notes.visible = view == "notes"
	# The other pages have their own way to begin one.
	_new.visible = view == "talk" and not _chat.turns.is_empty() and not _chat.holds()
	match view:
		"talk":
			_draw_chat()
		"earlier":
			_earlier.refresh()
		"notes":
			_notes.refresh()
	if had_keyboard:
		_keep_keyboard()


func _keep_keyboard() -> void:
	var focus := get_viewport().gui_get_focus_owner()
	if focus == null or (is_ancestor_of(focus) and not focus.is_visible_in_tree()):
		_focus_first()
		if view == "talk":
			_field.edit()


## Escape in the field that answers a proposal, or in a note's, leaves that
## first; the next is the drawer's.
func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed or key.echo or key.keycode != KEY_ESCAPE or not is_visible_in_tree():
		return
	var focus := get_viewport().gui_get_focus_owner()
	if focus == null or not is_ancestor_of(focus):
		return
	if focus.has_meta("answer_of"):
		_leave_answer(str(focus.get_meta("answer_of")))
	elif view != "notes" or not _notes.leave_field():
		return
	get_viewport().set_input_as_handled()


func _draw_chat() -> void:
	# What was typed at the home page's field is in the draft.
	if _field.text != _chat.draft:
		_field.text = _chat.draft
	# A look at a ride gives way to what the rider sends: nothing to stop first.
	_send.visible = not _chat.holds()
	_stop.visible = _chat.holds()
	_send.disabled = not _chat.is_available() or _chat.readiness() == "unavailable" \
		or not _chat.broken().is_empty()
	_draw_chips()
	var shape := _shape_now()
	var last := _live_text()
	if shape == _shape and _streaming and last != "":
		var said := Markdown.to_bbcode(last.strip_edges())
		if said == _streaming.text:
			return
		_streaming.text = said
	elif shape != _shape:
		_shape = shape
		var held := KeptFocus.hold(self)
		_rebuild()
		KeptFocus.give_back(self, held)
	else:
		return
	if _pinned >= 0.0:
		return
	_at_end = true
	_follow.call_deferred()


## What the core suggests asking, while nothing has been said: a click sends it.
func _draw_chips() -> void:
	var texts: Array = []
	if _chat.turns.is_empty() and not _chat.is_busy and not _send.disabled:
		texts = _chat.suggestions.map(func(one: Dictionary) -> String: return str(one.text))
	_chips.visible = not texts.is_empty()
	if str(texts) == _chips_shown:
		return
	_chips_shown = str(texts)
	var held := KeptFocus.hold(_chips)
	UI.clear(_chips)
	for i in texts.size():
		var words: String = texts[i]
		var chip := UI.button(words, "Pill", func() -> void: _chat.ask(words), CHIP)
		chip.set_meta("focus_key", "suggestion %d" % i)
		_chips.add_child(chip)
	KeptFocus.give_back(_chips, held)


## The text that is being written, or "".
func _live_text() -> String:
	if _chat.turns.is_empty() or not _chat.turns[-1].get("live", false):
		return ""
	var blocks: Array = _chat.turns[-1].blocks
	return blocks[-1].text if not blocks.is_empty() and blocks[-1].has("text") else ""


## Everything that is drawn but the words being written.
func _shape_now() -> String:
	var turns := _chat.turns.duplicate(true)
	if _live_text() != "":
		turns[-1].blocks[-1].text = ""
	return str([turns, _chat.is_busy, _chat.status, _chat.is_checking, _chat.retrying,
		_chat.is_available(), _chat.previews, _chat.unfolded, _core.object("proposals"),
		_chat.broken(), _chat.signing_in.get("url"), _chat.signing_in.get("sent"), _chat.sign_in_said,
		_chat.answer_open, _chat.answered, _chat.answers_elsewhere(), _chat.shown_conversation(),
		_coach_text(), _model(), _chat.working()])


## What the core says keeps the coach away, or "".
func _coach_text() -> String:
	return Format.text(_core.object("system"), "coach_text")


## The setting that chooses the coach's model, or {}.
func _model() -> Dictionary:
	for item in _core.object("settings").get("items", []):
		if str(item.key) == "coach.model":
			return item
	return {}


func _rebuild() -> void:
	UI.clear(_messages)
	_streaming = null
	var broken := _chat.broken()
	if not _chat.is_available() and broken.is_empty():
		var why := "Connecting to Coach…" if _core.status() != "ready" else \
			"The coach is not part of this installation."
		_messages.add_child(UI.paragraph(why, "Muted"))
		return
	var blocked := _chat.readiness() == "unavailable"
	if _chat.turns.is_empty() and not blocked:
		var opening := "Looking for your coach…" if _chat.is_checking \
			else "Ask about your week, a ride or your plan."
		var words := UI.paragraph(opening, "Muted")
		words.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		words.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		words.size_flags_vertical = Control.SIZE_EXPAND_FILL
		_messages.add_child(words)
	var shown := {}
	var cards := 0
	for turn in _chat.turns:
		# Something can be done about what went wrong last, not about what is past.
		var is_last: bool = is_same(turn, _chat.turns[-1])
		match turn.who:
			"rider":
				_messages.add_child(_bubble(turn.text))
			"note":
				_messages.add_child(UI.paragraph(turn.text, "SmallMuted"))
			"app":
				# What keeps the coach away is said below, in the rider's words.
				var said_below: bool = (blocked and turn.get("kind", "") in ["not_installed", "not_logged_in"]) \
					or (broken and turn.get("kind", "") == "not_running")
				# The line a look begins with: the app's, and no failure.
				if is_same(turn, _chat.turns[0]) and not turn.has("kind"):
					_messages.add_child(_aside(turn.text))
				elif not said_below:
					_messages.add_child(_failure(turn, is_last))
			"coach":
				# What he looked at stands over the answer, close to it.
				var looked := Format.text(turn, "looked")
				var over: Control = UI.paragraph(looked, "SmallMuted") if looked else null
				for block in turn.blocks:
					if block.has("text"):
						var answer := _answer(block.text)
						if turn.get("live", false):
							_streaming = answer
						if over:
							_messages.add_child(UI.vbox(6, [over, answer]))
							over = null
						else:
							_messages.add_child(answer)
					else:
						if over:
							_messages.add_child(over)
							over = null
						cards += _add_proposal(str(block.proposal), shown)
	for proposal in _chat.proposals_under_way():
		cards += _add_proposal(str(proposal.id), shown)
	# Before those that wait: they are later than what was declined.
	for id: String in _chat.answered.keys() + _chat.declining.keys():
		cards += _add_proposal(id, shown)
	# A change of the coach's that waits is here, wherever it was made.
	for proposal in _core.object("proposals").get("pending", []):
		if str(proposal.get("source", "")) == "coach":
			cards += _add_proposal(str(proposal.id), shown)
	_waiting_line()
	# Said at the end, where the conversation stands.
	if broken:
		_messages.add_child(UI.panel("Well",
			UI.vbox(10, [UI.paragraph(broken, "", 1.45), _start_again()])))
	elif blocked:
		_messages.add_child(_blocker(_chat.blocker()))


## One line for what the coach is doing, which changes in place. Nothing while his
## answer is being written: the words show it.
func _waiting_line() -> void:
	var working := _chat.working()
	if _chat.answers_elsewhere():
		_messages.add_child(UI.paragraph(CoachChat.ELSEWHERE, "SmallMuted"))
	elif _chat.retrying:
		_messages.add_child(UI.paragraph(_chat.retrying, "SmallMuted"))
	elif not working.is_empty():
		var words := str(working.text)
		var waits: bool = working.waits
		if words.is_empty() and _live_text() != "":
			return
		var line: Array = [] if waits else [WorkingDots.new()]
		if not words.is_empty():
			line.append(UI.label(words, "SmallMuted"))
		var row := UI.hbox(10, line)
		row.name = "Working"
		_messages.add_child(row)


## A line of the app's about the conversation, neither the rider's nor the coach's.
func _aside(text: String) -> Control:
	var words := UI.paragraph(text, "SmallMuted", 1.4)
	words.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	return words


func _blocker(failure: Dictionary) -> Control:
	var state := str(failure.get("state", ""))
	# The core words what keeps the coach away; before it has, the chat's sentence.
	var words := _coach_text() if _coach_text() else str(failure.get("text", ""))
	var parts: Array = []
	match state:
		"not_installed":
			parts = [UI.paragraph("Claude Code is not installed", "Subtitle", 1.3),
				UI.paragraph(words, "Muted", 1.45),
				UI.paragraph("Installing it takes a terminal.", "SmallMuted", 1.45), _check_again(),
				UI.button("How to install it", "", func() -> void: OS.shell_open(HELP))]
		"not_signed_in":
			# The core's words point to the button under them.
			parts = [UI.paragraph("Claude Code is not signed in", "Subtitle", 1.3),
				UI.paragraph(words, "Muted", 1.45)]
			parts.append_array(_sign_in())
			parts.append(_check_again())
		_:
			parts = [UI.paragraph("The coach cannot be reached", "Subtitle", 1.3),
				UI.paragraph(words, "Muted", 1.45), _check_again()]
	return UI.panel("Well", UI.vbox(10, parts))


func _check_again() -> Button:
	var again := UI.button("Checking…" if _chat.is_checking else "Check again", "",
		func() -> void: _chat.check())
	again.disabled = _chat.is_checking
	again.set_meta("focus_key", "check again")
	return again


## Signing in from here: the button, then the page and the code it shows.
func _sign_in() -> Array:
	var parts: Array = []
	if _chat.signing_in.is_empty():
		if _chat.sign_in_said:
			parts.append(UI.paragraph(_chat.sign_in_said, "", 1.45))
		var start := UI.button("Sign in", "Primary", func() -> void: _chat.sign_in())
		start.set_meta("focus_key", "sign in")
		parts.append(start)
		return parts
	var url := str(_chat.signing_in.url)
	if url.is_empty():
		parts.append(UI.paragraph("Asking for the sign-in page…", "Muted"))
	else:
		parts.append(UI.paragraph("Sign in there, then paste the code here.", "Muted", 1.45))
		# Only a web address is handed to the desktop.
		if url.begins_with("https://"):
			var open := LinkButton.new()
			open.text = "Open the sign-in page"
			open.pressed.connect(func() -> void: OS.shell_open(url))
			parts.append(open)
		var address := LineEdit.new()
		address.text = url
		address.editable = false
		address.set_meta("focus_key", "sign-in address")
		parts.append(address)
		var code := LineEdit.new()
		code.placeholder_text = "Code"
		code.text = _chat.code_draft
		code.set_meta("focus_key", "sign-in code")
		code.text_changed.connect(func(text: String) -> void: _chat.code_draft = text)
		code.text_submitted.connect(func(_text: String) -> void: _chat.send_code())
		var send := UI.button("Checking the code…" if _chat.signing_in.sent else "Send code", "Primary",
			func() -> void: _chat.send_code())
		send.disabled = _chat.signing_in.sent
		parts.append_array([code, send])
	parts.append(UI.button("Cancel", "", func() -> void: _chat.cancel_sign_in()))
	return parts


func _start_again() -> Button:
	var button := UI.button("Start it again", "Primary", func() -> void: _chat.restart())
	button.set_meta("focus_key", "start the coach again")
	return button


## What went wrong, and what can be done about it: an action where the app has
## one, words where it does not.
func _failure(turn: Dictionary, is_last: bool) -> Control:
	var words := UI.paragraph(turn.text, "Muted", 1.45)
	words.add_theme_color_override("font_color", Tokens.c("warning"))
	var box := UI.vbox(8, [words])
	if not is_last:
		return box
	var kind := str(turn.get("kind", ""))
	if turn.get("retry_text", "") != "":
		box.add_child(UI.paragraph("You can ask again after %s." % turn.retry_text, "SmallMuted"))
	if kind in PASSES:
		_send_again(box, "Send again")
	elif kind in FAULTS:
		box.add_child(UI.paragraph(FAULT_SAID, "SmallMuted", 1.45))
	# Signing in and looking again are in what keeps the coach away, below.
	for offer: Dictionary in turn.get("offers", []):
		match str(offer.action):
			"restart":
				box.add_child(_start_again())
			"begin_anew":
				var fresh := UI.button(str(offer.label), "Pill", func() -> void: _chat.start_anew())
				fresh.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
				box.add_child(fresh)
			"check_account":
				box.add_child(UI.paragraph(ACCOUNT_BY_HAND, "SmallMuted", 1.45))
			"choose_model":
				if not _model().is_empty():
					box.add_child(_models(_model()))
			"try_again":
				_send_again(box, str(offer.label))
	return box


## The last question once more, unless an answer is under way.
func _send_again(box: Control, label: String) -> void:
	if _chat.is_busy or not _chat.last_asked():
		return
	var again := UI.button(label, "Pill", func() -> void: _chat.ask(_chat.last_asked()))
	again.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	box.add_child(again)


func _models(setting: Dictionary) -> Control:
	var pills: Array = []
	for option in setting.form.choice:
		var value := str(option.value)
		var pill := UI.button(str(option.label), "Primary" if value == str(setting.value) else "Pill",
			func() -> void: _core.act("set_setting", {"key": "coach.model", "value": value}))
		pill.set_meta("focus_key", "model " + value)
		pill.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		pills.append(pill)
	return UI.vbox(6, pills)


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


func _answer(text: String) -> RichTextLabel:
	var rich := RichTextLabel.new()
	rich.bbcode_enabled = true
	rich.fit_content = true
	rich.scroll_active = false
	rich.selection_enabled = true
	rich.context_menu_enabled = true
	rich.focus_mode = Control.FOCUS_CLICK
	rich.text = Markdown.to_bbcode(text.strip_edges())
	return rich


## Adds the card of a proposal, once; says how many it added.
func _add_proposal(id: String, shown: Dictionary) -> int:
	if shown.has(id):
		return 0
	var proposals := _core.object("proposals")
	for list in ["pending", "recent"]:
		for proposal in proposals.get(list, []):
			if str(proposal.id) == id:
				shown[id] = true
				if str(proposal.status) == "pending":
					_chat.want_preview(id)
				var card := ProposalPanel.new(proposal, "coach", _chat.previews.get(id, {}), _chat.unfolded.has(id),
					{"open": _chat.answer_open == id, "draft": _chat.answer_drafts.get(id, "")})
				card.answer_opened.connect(_open_answer)
				card.answer_left.connect(_leave_answer)
				card.answer_typed.connect(func(which: String, words: String) -> void:
					_chat.answer_drafts[which] = words)
				card.answered_in_words.connect(func(which: String, words: String) -> void:
					_chat.decline_with(which, words))
				card.preview_toggled.connect(_chat.unfold)
				card.answered.connect(func(which: String, accept: bool) -> void:
					_core.act("accept" if accept else "decline",
						{"id": which} if accept else {"id": which, "note": ""}))
				card.undo_wanted.connect(func(which: String) -> void: _core.act("undo", {"id": which}))
				_messages.add_child(card)
				return 1
	return 0


## Puts the field to answer in words where the card's buttons are. Nothing above
## them moves: the thread stays where it is.
func _open_answer(id: String) -> void:
	_change_foot(id, "answer field ")


func _leave_answer(id: String) -> void:
	_change_foot("", "answer ", id)


func _change_foot(open: String, key: String, of := "") -> void:
	_pinned = _scroll.get_v_scroll_bar().value
	_chat.open_answer(open)
	KeptFocus.give_back(self, KeptFocus.on(key + (open if of.is_empty() else of), false))
	await get_tree().process_frame
	await get_tree().process_frame
	_pinned = -1.0


func _follow() -> void:
	if is_inside_tree():
		_scroll.scroll_vertical = int(_scroll.get_v_scroll_bar().max_value)
