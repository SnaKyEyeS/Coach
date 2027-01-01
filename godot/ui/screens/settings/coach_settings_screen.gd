extends "res://ui/screens/settings/setting_rows.gd"
## The coach's page of the settings: at the left who coaches, chosen from a list
## where there are several, and his card; at the right what the rider lets him do. Reads `settings` and
## `system`, and the providers as the chat tells them.

const CoachCard := preload("res://ui/screens/settings/coach_card.gd")
## The settings that the provider's card holds.
const ON_THE_CARD := ["coach.model", "coach.effort"]


## Whether the card last made had its line for what to do.
var _had_row := false


func _ready() -> void:
	super()
	shell.chat.cards_changed.connect(queue_refresh)
	shell.chat.list_providers()


func watched() -> Array[String]:
	return ["settings", "system"]


func layout_key() -> String:
	return "narrow" if size.x < Tokens.NARROW else "wide"


func compose() -> Control:
	var items: Array = core.object("settings").get("items", [])
	if items.is_empty():
		return page(UI.label("Waiting for the settings…", "Muted"))
	var columns := BoxContainer.new()
	columns.vertical = layout_key() == "narrow"
	columns.add_theme_constant_override("separation", 24)
	var words: Dictionary = shell.chat.providers.get("words", {})
	var mine: Array = items.filter(func(item: Dictionary) -> bool:
		return str(item.section) == COACH and str(item.key) not in ON_THE_CARD)
	var cards: Array[Control] = [_who(words), _card(str(words.get("may", COACH)), mine)]
	for card: Control in cards:
		card.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		columns.add_child(UI.expand(card))
	return page(columns)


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
	var row := UI.hbox(10, [UI.expand(UI.label(heading)), _coach()])
	row.name = "Who"
	var chosen := CoachCard.new(shell, card, words, _had_row)
	_had_row = chosen.has_row
	return UI.card(heading, [row, UI.rule(), chosen], 14)


## The list to choose from; of one alone its name, which takes the list's room.
func _coach() -> Control:
	var cards: Array = shell.chat.providers.get("cards", [])
	var room := Vector2(320, Tokens.TARGET)
	if cards.size() == 1:
		var only := UI.label(str(cards[0].name))
		only.name = "Only"
		only.custom_minimum_size = room
		only.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		only.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		return only
	var list := OptionButton.new()
	list.theme_type_variation = "Dropdown"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = room
	list.set_meta("focus_key", "coach.provider")
	for i in cards.size():
		list.add_item(str(cards[i].name))
		if str(cards[i].id) == str(shell.chat.providers.chosen):
			list.select(i)
	list.disabled = shell.chat.is_pressed
	list.item_selected.connect(func(index: int) -> void: shell.chat.choose_provider(str(cards[index].id)))
	return list
