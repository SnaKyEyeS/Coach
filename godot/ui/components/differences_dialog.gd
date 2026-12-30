class_name DifferencesDialog
extends Popover
## What is different at intervals.icu, one row each: what it is, how it is here
## and how it is there, and under each side the answer that keeps it. The words
## and the commands are the core's (`sync`, and `proposals` for what was taken
## over). A row stays where it is while the dialog is up: once it is answered it
## says what was done, so that nothing slides under the pointer.
##
## A question is of what was asked: it keeps the answer that was offered then,
## and is taken back once the core tells the row otherwise.

const WIDE := 1000.0
## The columns' shares of the width: the name, then the two sides.
const NAME_SHARE := 0.74
const BUTTON_HEIGHT := Tokens.BAR_BUTTON


## A question that is asked in a row, as it was when its button was pressed.
class Asked:
	var side: String
	var difference: Dictionary
	## Of the button that asked.
	var width: float

	func _init(of_side: String, of_difference: Dictionary, wide: float) -> void:
		side = of_side
		difference = of_difference
		width = wide

var _shell: Shell
var _list := VBoxContainer.new()
## The rows in the order they came, by the difference's id.
var _order: Array[String] = []
## The difference as it was last told.
var _told := {}
## What was answered: {"mark", "line"} of an answer, {"mark", "proposal"} of a
## proposal that was applied.
var _done := {}
## The core's sentence where an answer was refused.
var _refused := {}
## The question that is asked, by the difference's id.
var _asking := {}
## The question was just opened: the keyboard goes to "Cancel".
var _focus_cancel := false
## Answers on their way.
var _sending := {}
## The row to show first and to outline.
var _at := ""


func _init(shell: Shell, at := "") -> void:
	_shell = shell
	_at = at
	_list.add_theme_constant_override("separation", 0)
	super(_list, WIDE)
	name = "Differences"
	_make()


func _ready() -> void:
	super()
	_shell.core.changed.connect(_on_changed)
	if not _at.is_empty():
		_show_row()


## Once the rows have their places.
func _show_row() -> void:
	for i in 3:
		await get_tree().process_frame
	var row := _list.find_child(_row_name(_at), false, false) as Control
	if row and is_inside_tree():
		_scroll.ensure_control_visible(row)


## A question that is asked in a row is taken back first.
func escape() -> bool:
	if _asking.is_empty():
		return false
	_asking.clear()
	_make()
	return true


func _on_changed(area: String) -> void:
	if area in ["sync", "proposals"] and not is_queued_for_deletion():
		_make()


func _row_name(id: String) -> String:
	return "Row " + id.validate_node_name()


func _make() -> void:
	var sync := _shell.core.object("sync")
	var now := {}
	for one: Dictionary in sync.get("differences", []):
		var id := str(one.id)
		now[id] = one
		if not _order.has(id):
			_order.append(id)
		_told[id] = one
	for id: String in _asking.keys():
		var asked: Asked = _asking[id]
		var one: Dictionary = now.get(id, {})
		if one.is_empty() or str(one.mark) != str(asked.difference.mark) \
				or one[asked.side].offer != asked.difference[asked.side].offer:
			_asking.erase(id)
			_refused[id] = str(sync.changed_text)
	var held: KeptFocus.Held = KeptFocus.hold(self) if is_inside_tree() else null
	var scrolled := _scroll.scroll_vertical
	UI.clear(_list)
	_list.add_child(_head())
	if not _order.is_empty():
		_list.add_child(_columns(null, UI.caps("Here"), UI.caps("intervals.icu"), 6))
	for id in _order:
		_list.add_child(UI.rule())
		_list.add_child(_row(id, now.get(id)))
	# What is not among the rows, as nothing is answered about it here.
	for key: String in ["held_back_text", "refused_text"]:
		var words := Format.text(sync, key)
		if words:
			if _list.get_child_count() > 1:
				_list.add_child(UI.rule())
			_list.add_child(UI.margin(UI.paragraph(words, "SmallMuted", 1.4), 10, 10))
	if held and not KeptFocus.give_back(self, held):
		_panel.grab_focus()
	_scroll.set_deferred("scroll_vertical", scrolled)


func _head() -> Control:
	var title := UI.paragraph("Differences with intervals.icu", "Title", 1.2)
	var close := UI.icon_button("×", "Close", func() -> void: close_requested.emit(), 22)
	close.set_meta("focus_key", "differences close")
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return UI.margin(UI.hbox(16, [UI.expand(title), close]), 10, 4)


## Three columns of the same widths in every row.
func _columns(named: Control, here: Control, there: Control, down: int) -> Control:
	var cells: Array = []
	for one: Array in [[named, NAME_SHARE], [here, 1.0], [there, 1.0]]:
		var cell := VBoxContainer.new()
		cell.add_theme_constant_override("separation", 6)
		cell.custom_minimum_size.x = 20
		if one[0]:
			cell.add_child(one[0])
		cells.append(UI.expand(cell, one[1]))
	return UI.margin(UI.hbox(16, cells), 10, down)


## The row of `id`: as the core tells it `now`, or, once it is gone or answered,
## as it was.
func _row(id: String, now: Variant) -> Control:
	var done: Dictionary = _done.get(id, {})
	# What is asked anew after an answer, or left over by a proposal, is asked.
	if not done.is_empty() and now != null and str(now.mark) != str(done.mark):
		_done.erase(id)
		done = {}
	var difference: Dictionary = now if now != null and done.is_empty() else _told[id]
	var line := str(done.get("line", ""))
	var proposal: Variant = difference.get("proposal")
	if done.has("proposal"):
		line = _decided(str(done.proposal))
	elif done.is_empty() and now == null and not _sending.has(id) and not _refused.has(id):
		# Gone while the dialog was up: applied elsewhere, or no longer so.
		if proposal != null:
			line = _decided(str(proposal))
		if line.is_empty():
			line = Format.text(_shell.core.object("sync"), "gone_text")
	var is_open := done.is_empty() and now != null
	var title := UI.paragraph(str(difference.name), "Subtitle", 1.2)
	var second := " · ".join([Format.text(difference, "day_text"), str(difference.what_text)].filter(
		func(part: String) -> bool: return not part.is_empty()))
	var named := UI.vbox(3, [title, UI.paragraph(second, "SmallMuted", 1.35)])
	if _refused.has(id):
		var why := UI.paragraph(str(_refused[id]), "SmallMuted", 1.35)
		why.name = "Refused"
		why.add_theme_color_override("font_color", Tokens.c("warning"))
		named.add_child(why)
	var sides := {}
	for side: String in ["here", "there"]:
		sides[side] = _side(id, difference, side, is_open)
	if not line.is_empty():
		var said := UI.paragraph(line, "SmallMuted", 1.35)
		said.name = "Done"
		sides.here.add_child(said)
	var row := PanelContainer.new()
	row.name = _row_name(id)
	var outline: StyleBox = ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("accent"), 8, 2) \
		if id == _at else StyleBoxEmpty.new()
	row.add_theme_stylebox_override("panel", ThemeBuilder.pad(outline, 0, 0))
	row.add_child(_columns(named, sides.here, sides.there, 7))
	return row


## What a side has, and under it what can be answered.
func _side(id: String, difference: Dictionary, side: String, is_open: bool) -> VBoxContainer:
	var told: Dictionary = difference[side]
	var box := UI.vbox(6, [])
	var asked: Asked = _asking.get(id)
	var offer: Variant = told.get("offer")
	if is_open and asked != null and asked.side == side:
		box.add_child(_question(id, asked))
		return box
	# While one side asks, the other says nothing.
	if is_open and asked != null:
		return box
	box.add_child(UI.paragraph(str(told.text), "", 1.35))
	if not is_open:
		return box
	if side == "there" and difference.get("proposal") != null:
		_proposal(box, id, difference)
	if offer != null:
		var button := _button(str(offer.label), "%s %s" % [id, side], offer)
		button.pressed.connect(_press.bind(id, side, difference, button))
		box.add_child(UI.flow(8, [button]))
	return box


## "Cancel" stands where the pressed button was and is as wide, so that a second
## click in the same place takes the question back; the yes comes after it.
func _question(id: String, asked: Asked) -> VBoxContainer:
	var told: Dictionary = asked.difference[asked.side]
	var no := UI.button("Cancel", "", func() -> void:
		_asking.erase(id)
		_make(), BUTTON_HEIGHT)
	no.custom_minimum_size.x = asked.width
	no.set_meta("focus_key", "differences %s no" % id)
	if _focus_cancel:
		_focus_cancel = false
		no.ready.connect(no.grab_focus.bind(true), CONNECT_DEFERRED)
	var yes := _button(str(told.yes_text), id + " yes", told.offer)
	yes.pressed.connect(_send.bind(id, asked.side, asked.difference))
	return UI.vbox(6, [UI.paragraph(str(told.offer.confirm_text), "", 1.35), UI.flow(8, [no, yes])])


func _button(label: String, key: String, offer: Dictionary) -> Button:
	var button := UI.button(label, "", Callable(), BUTTON_HEIGHT)
	button.set_meta("focus_key", "differences " + key)
	var refused: Variant = offer.get("refused_text")
	button.disabled = refused != null or _sending.has(key.get_slice(" ", 0)) \
		or not _shell.is_ready_for_commands()
	button.tooltip_text = "" if refused == null else str(refused)
	return button


func _card(proposal: String) -> Dictionary:
	var proposals := _shell.core.object("proposals")
	for list: String in ["pending", "recent"]:
		for card: Dictionary in proposals.get(list, []):
			if str(card.id) == proposal:
				return card
	return {}


## What became of a proposal, in the core's words.
func _decided(proposal: String) -> String:
	var card := _card(proposal)
	return "" if card.is_empty() or str(card.status) == "pending" else str(card.status_text)


## "Apply" and "Decline" of the proposal that waits, with what it says of itself.
func _proposal(box: VBoxContainer, id: String, difference: Dictionary) -> void:
	var proposal := str(difference.proposal)
	var buttons: Array = []
	var why := ""
	for offer: Dictionary in _card(proposal).get("offers", []):
		if not str(offer.action) in ["accept", "decline"]:
			continue
		var button := _button(str(offer.label), "%s %s" % [id, offer.action], offer)
		button.pressed.connect(_answer.bind(id, difference, offer))
		buttons.append(button)
		why = Format.text(offer, "refused_text", why)
	if not buttons.is_empty():
		box.add_child(UI.flow(8, buttons))
	for words: String in [why, Format.text(difference, "proposal_text")]:
		if words:
			box.add_child(UI.paragraph(words, "SmallMuted", 1.35))


## `difference` is the row as it was when the button was made.
func _press(id: String, side: String, difference: Dictionary, button: Button) -> void:
	_refused.erase(id)
	if difference[side].offer.get("confirm_text") == null:
		_send(id, side, difference)
		return
	# One question at a time.
	_asking = {id: Asked.new(side, difference, button.size.x)}
	_focus_cancel = true
	_make()


## Sends the answer of one side, as the core offered it.
func _send(id: String, side: String, difference: Dictionary) -> void:
	var told: Dictionary = difference[side]
	var line := Format.text(told, "done_text")
	_asking.erase(id)
	var taken: Dictionary = await _carry(id, told.offer.command)
	if taken.get("ok", false) and not line.is_empty():
		_done[id] = {"mark": str(difference.mark), "line": line}
		# The row says what was answered, not what may be asked next.
		_told[id] = difference
	_make()


## Applies or declines the proposal of a row.
func _answer(id: String, difference: Dictionary, offer: Dictionary) -> void:
	_refused.erase(id)
	var result: Dictionary = await _carry(id, offer.command)
	if result.get("ok", false) and str(offer.action) == "accept":
		_done[id] = {"mark": str(difference.mark), "proposal": str(difference.proposal)}
	_make()


## A refusal is said in the row.
func _carry(id: String, command: Variant) -> Dictionary:
	_sending[id] = true
	_make()
	var result: Dictionary = await _shell.core.send(command)
	_sending.erase(id)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		_refused[id] = str(failure.get("message", CoreProxy.REFUSED))
	return result
