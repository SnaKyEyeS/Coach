extends "res://ui/screens/settings/setting_rows.gd"
## The coach's page of the settings: at the left who coaches, chosen from a list
## where there are several, and his card; at the right what the rider lets him do. Reads `settings` and
## `system`, and the providers as the chat tells them.

const CoachCard := preload("res://ui/screens/settings/coach_card.gd")
## The settings that the provider's card holds.
const ON_THE_CARD := ["coach.model", "coach.effort"]


## What the page's frame was made from; while it holds, what the core tells is
## drawn in place.
var _frame := ""
var _mine := ""
var _who_row: Control
var _chosen: CoachCard
var _may: Control


func _ready() -> void:
	super()
	shell.chat.cards_changed.connect(queue_refresh)
	shell.chat.list_providers()


func watched() -> Array[String]:
	return ["settings", "system"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


## The page is made once: a card told again changes only what it changes, so
## that a press in flight is not lost.
func refresh() -> void:
	if not _stands():
		super()
		return
	_pending = false
	if waits_for_a_list():
		return
	_tell()


## Whether the frame that is there is the one to have.
func _stands() -> bool:
	return is_instance_valid(_chosen) and _chosen.is_inside_tree() and _frame == _frame_now()


func _frame_now() -> String:
	return str([layout_key(), core.object("settings").get("items", []).is_empty(), shell.chat.broken(),
		shell.chat.card().is_empty(), shell.chat.providers.get("words", {})])


## What the rider lets the coach do, as it is drawn.
func _mine_now() -> Array:
	var items: Array = core.object("settings").get("items", [])
	return items.filter(func(item: Dictionary) -> bool:
		return str(item.section) == COACH and str(item.key) not in ON_THE_CARD)


func compose() -> Control:
	_who_row = null
	_chosen = null
	_may = null
	_asked = ""
	if core.object("settings").get("items", []).is_empty():
		_frame = ""
		return page(UI.label("Waiting for the settings…", "Muted"))
	_frame = _frame_now()
	var columns := BoxContainer.new()
	columns.vertical = layout_key() == "narrow"
	columns.add_theme_constant_override("separation", 24)
	var words: Dictionary = shell.chat.providers.get("words", {})
	var mine := _mine_now()
	_mine = var_to_str(mine)
	_may = _card(str(words.get("may", COACH)), mine)
	var cards: Array[Control] = [_who(words), _may]
	for card: Control in cards:
		card.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		columns.add_child(UI.expand(card))
	return page(columns)


## Draws in place what the core tells now.
func _tell() -> void:
	var words: Dictionary = shell.chat.providers.get("words", {})
	if _chosen:
		_tell_who(words)
		_chosen.show_card(shell.chat.card(), words)
	var mine := _mine_now()
	if var_to_str(mine) != _mine and _may:
		_mine = var_to_str(mine)
		_asked = ""
		var held := KeptFocus.hold(_may)
		var made := _card(str(words.get("may", COACH)), mine)
		made.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		UI.expand(made)
		_may.add_sibling(made)
		_may.get_parent().remove_child(_may)
		_may.queue_free()
		_may = made
		KeptFocus.give_back(_may, held)


## The choice of the coach and, under a thin line, the chosen one's card.
func _who(words: Dictionary) -> Control:
	var heading := str(words.get("coach", COACH))
	var broken := shell.chat.broken()
	if broken:
		var again := UI.button("Start it again", "Primary", func() -> void: shell.chat.restart())
		again.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		return UI.card(heading, [UI.paragraph(broken, "", 1.45), again], 14)
	var card := shell.chat.card()
	if card.is_empty():
		var said := Format.text(core.object("system"), "coach_text",
			Format.text(core.object("system"), "coach_state_text"))
		return UI.card(heading, [UI.paragraph(said, "Muted", 1.45)], 14)
	_who_row = UI.hbox(10, [UI.expand(UI.label(heading))])
	_who_row.get_child(0).set_meta(Slots.SLOT, "heading")
	_who_row.name = "Who"
	_chosen = CoachCard.new(shell)
	var all := UI.card(heading, [_who_row, UI.rule(), _chosen], 14)
	_tell_who(words)
	# Drawn once it is in the page, where its keyboard is looked after.
	_chosen.ready.connect(func() -> void: _chosen.show_card(shell.chat.card(), words))
	return all


## The list to choose from; of one alone its name, which takes the list's room.
func _tell_who(_words: Dictionary) -> void:
	var cards: Array = shell.chat.providers.get("cards", [])
	Slots.fill(_who_row, [
		["heading", Callable(), func(_node: Control) -> void: pass],
		["only", _make_only, _tell_only.bind(cards)] if cards.size() == 1 else
			["list", _make_list, _tell_list.bind(cards)]])


func _make_only() -> Control:
	var only := UI.label("")
	only.name = "Only"
	only.custom_minimum_size = Vector2(320, Tokens.TARGET)
	only.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	only.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	return only


func _tell_only(only: Label, cards: Array) -> void:
	only.text = str(cards[0].name)


func _make_list() -> Control:
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.custom_minimum_size = Vector2(320, Tokens.TARGET)
	list.set_meta("focus_key", "coach.provider")
	UI.cut_list(list)
	UI.core_list(list, func(index: int) -> void:
		shell.chat.choose_provider(str(list.get_meta("cards")[index].id)))
	return list


func _tell_list(list: OptionButton, cards: Array) -> void:
	list.set_meta("cards", cards)
	if list.item_count != cards.size():
		list.clear()
		for i in cards.size():
			list.add_item("")
	var chosen := -1
	for i in cards.size():
		if list.get_item_text(i) != str(cards[i].name):
			list.set_item_text(i, str(cards[i].name))
		if str(cards[i].id) == str(shell.chat.providers.chosen):
			chosen = i
	list.disabled = shell.chat.is_pressed
	UI.choose_item(list, chosen)
