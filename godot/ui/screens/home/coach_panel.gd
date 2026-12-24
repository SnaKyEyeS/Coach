extends PanelContainer
## The conversation with the coach beside the calendar. Text streams into the
## last answer without remaking the rest.

signal closed

const COACH_TEXT_WIDTH := 372.0
## Where Anthropic says how to install and sign in (not checked from here).
const HELP := "https://docs.claude.com/en/docs/claude-code/setup"
## Remedies after which sending the same again makes sense.
const AGAIN := ["try_again", "wait"]
## What the rider can do where the app has no action for it.
const BY_HAND := {
	"check_account": "Look at the plan and billing of your Claude account, in a web browser.",
	"report": "There is nothing to press for this: it is a fault of the app.",
}

var _core: CoreProxy
var _chat: CoachChat
var _messages := VBoxContainer.new()
var _scroll := ScrollContainer.new()
var _input := LineEdit.new()
var _send: Button
var _stop: Button
var _new: Button
var _shape := ""
var _streaming: RichTextLabel


func _init(core: CoreProxy, chat: CoachChat) -> void:
	_core = core
	_chat = chat
	theme_type_variation = "SidePanel"
	var close := UI.icon_button("×", "Close the coach panel", func() -> void: closed.emit(), 20)
	var title := UI.expand(UI.label("Coach", "Subtitle"))
	_new = UI.button("New", "Pill", func() -> void: _chat.start_anew())
	_new.tooltip_text = "Start a new conversation"
	_new.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var head := UI.margin(UI.hbox(8, [title, _new, close]), 18, 8, 8, 8)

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
	_stop = UI.button("Stop", "", func() -> void: _chat.stop(), 46)
	_stop.tooltip_text = "Stop the answer"
	var row := UI.margin(UI.hbox(8, [_input, _send, _stop]), 12, 12)

	add_child(UI.vbox(0, [head, UI.rule(), _scroll, UI.rule(), row]))


func _ready() -> void:
	_chat.changed.connect(_update)
	_chat.check()
	_update()
	_input.grab_focus.call_deferred(true)
	_input.set_deferred("caret_column", _input.text.length())


func _exit_tree() -> void:
	if _chat.changed.is_connected(_update):
		_chat.changed.disconnect(_update)


func _submit() -> void:
	if _send.disabled or _input.text.strip_edges().is_empty():
		return
	var text := _input.text
	_input.clear()
	_chat.ask(text)


func _update() -> void:
	_send.visible = not _chat.is_busy
	_stop.visible = _chat.is_busy
	_send.disabled = not _chat.is_available() or _chat.readiness() == "unavailable"
	_new.visible = not _chat.turns.is_empty() and not _chat.is_busy
	var shape := _shape_now()
	var last := _live_text()
	if shape == _shape and _streaming and last != "":
		_streaming.text = Markdown.to_bbcode(last.strip_edges())
	elif shape != _shape:
		_shape = shape
		_rebuild()
	_follow.call_deferred()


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
		_broken(), _model()])


## What the core says does not work of the coach's part of the app.
func _broken() -> String:
	for failure in _core.object("system").get("unavailable", []):
		if str(failure.service) == "chat":
			return str(failure.text)
	return ""


## The setting that chooses the coach's model, or {}.
func _model() -> Dictionary:
	for item in _core.object("settings").get("items", []):
		if str(item.key) == "coach.model":
			return item
	return {}


func _rebuild() -> void:
	UI.clear(_messages)
	_streaming = null
	if _broken():
		_messages.add_child(UI.paragraph(_broken(), "Muted", 1.45))
	if not _chat.is_available():
		var why := "Connecting to Coach…" if _core.status() != "ready" else \
			"The coach is not part of this installation."
		_messages.add_child(UI.paragraph(why, "Muted"))
		return
	var blocked := _chat.readiness() == "unavailable"
	if _chat.turns.is_empty() and not blocked:
		var opening := "Looking for your coach…" if _chat.is_checking \
			else "Ask about your week, a ride or your plan."
		_messages.add_child(UI.paragraph(opening, "Muted"))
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
				if not (blocked and turn.get("kind", "") in ["not_installed", "not_logged_in"]):
					_messages.add_child(_failure(turn, is_last))
			"coach":
				for block in turn.blocks:
					if block.has("text"):
						var answer := _answer(block.text)
						if turn.get("live", false):
							_streaming = answer
						_messages.add_child(answer)
					elif block.has("tool"):
						_messages.add_child(_tool(block))
					else:
						cards += _add_proposal(str(block.proposal), shown)
	for proposal in _chat.proposals_under_way():
		cards += _add_proposal(str(proposal.id), shown)
	# A change of the coach's that waits is here, wherever it was made.
	for proposal in _core.object("proposals").get("pending", []):
		if str(proposal.get("source", "")) == "coach":
			cards += _add_proposal(str(proposal.id), shown)
	_waiting_line()
	if blocked:
		_messages.add_child(_blocker(_chat.blocker()))


func _waiting_line() -> void:
	if _chat.retrying:
		_messages.add_child(UI.paragraph(_chat.retrying, "SmallMuted"))
	elif _chat.is_busy and not _chat.turns.is_empty():
		var last: Dictionary = _chat.turns[-1]
		if last.who == "rider":
			_messages.add_child(UI.label("Connecting to your coach…", "SmallMuted"))
		elif last.get("live", false) and last.blocks.is_empty():
			_messages.add_child(UI.label("Thinking…", "SmallMuted"))


func _blocker(failure: Dictionary) -> Control:
	var kind := str(failure.get("kind", ""))
	var heading := "The coach cannot be reached"
	var words := str(failure.get("message", ""))
	var help := ""
	if kind == "not_installed":
		heading = "Claude Code is not installed"
		words = "Your coach is Claude, reached through the Claude Code program with your Claude subscription. The app cannot install it for you yet: follow Anthropic's guide, which uses a terminal, then check again."
		help = "How to install it"
	elif kind == "not_logged_in":
		heading = "Claude Code is not signed in"
		words = "The app cannot sign you in yet. Open a terminal, run \"claude auth login\", finish in the browser it opens, then check again."
		help = "How to sign in"
	var buttons := UI.hbox(10)
	var again := UI.button("Checking…" if _chat.is_checking else "Check again", "Primary",
		func() -> void: _chat.check())
	again.disabled = _chat.is_checking
	again.set_meta("focus_key", "check again")
	buttons.add_child(UI.expand(again))
	if help:
		buttons.add_child(UI.expand(UI.button(help, "", func() -> void: OS.shell_open(HELP))))
	var box := UI.vbox(10, [UI.paragraph(heading, "Subtitle", 1.3),
		UI.paragraph(words, "Muted", 1.45), buttons])
	return UI.panel("Well", box)


## What went wrong, and what can be done about it: an action where the app has
## one, words where it does not.
func _failure(turn: Dictionary, is_last: bool) -> Control:
	var words := UI.paragraph(turn.text, "Muted", 1.45)
	words.add_theme_color_override("font_color", Tokens.c("warning"))
	var box := UI.vbox(8, [words])
	var remedy: String = turn.get("remedy", "") if is_last else ""
	if BY_HAND.has(remedy):
		box.add_child(UI.paragraph(BY_HAND[remedy], "SmallMuted", 1.45))
	elif remedy == "choose_model" and not _model().is_empty():
		box.add_child(_models(_model()))
	elif remedy in AGAIN and not _chat.is_busy and _chat.last_asked():
		if turn.get("retry_at") != null:
			box.add_child(UI.paragraph("You can ask again after %s." % Format.clock_time(turn.retry_at), "SmallMuted"))
		var again := UI.button("Send again", "Pill", func() -> void: _chat.ask(_chat.last_asked()))
		again.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		box.add_child(again)
	return box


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


func _tool(block: Dictionary) -> Control:
	var done: bool = block.done
	var failed: bool = block.get("failed", false)
	var colour := Tokens.c("warning" if failed else "good" if done else "accent")
	var dot := DeviceStatus.Dot.new(colour, not done, 7)
	var words: String = block.label
	if failed:
		words += ": it did not work"
	elif done:
		words = words.replace(" (waiting for you)", "")
	else:
		words += "…"
	return UI.hbox(8, [dot, UI.label(words, "SmallMuted")])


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
				var card := ProposalCard.new(proposal, "coach", _chat.was_applied_freely(proposal),
					_chat.previews.get(id, {}), _chat.unfolded.has(id))
				card.preview_toggled.connect(_chat.unfold)
				card.answered.connect(func(which: String, accept: bool) -> void:
					_core.act("accept" if accept else "decline",
						{"id": which} if accept else {"id": which, "note": ""}))
				card.undo_wanted.connect(func(which: String) -> void: _core.act("undo", {"id": which}))
				_messages.add_child(card)
				return 1
	return 0


func _follow() -> void:
	if is_inside_tree():
		_scroll.scroll_vertical = int(_scroll.get_v_scroll_bar().max_value)
