class_name OfferMenu
extends VBoxContainer
## What the core offers on a thing, as the lines of a menu under its "…". One
## that is to be confirmed asks first, in the menu's place. One that needs
## something from the rider first is left out: the menu has no way to ask.
## An offer with a button of its own needs no menu, only its question.

## The command of the offer that was taken.
signal picked(command: Variant)
## The question that stood alone was answered with no.
signal declined

var _offers: Array[CoreTypes.Offer]
var _asked: CoreTypes.Offer


func _init(offers: Array[CoreTypes.Offer], asked: CoreTypes.Offer = null) -> void:
	_offers = offers
	_asked = asked
	add_theme_constant_override("separation", 2)
	set_meta(Popover.WIDTH, 210.0)
	_compose()


## The question of an offer alone, for the button that is its own.
static func question(offer: CoreTypes.Offer) -> OfferMenu:
	return OfferMenu.new([] as Array[CoreTypes.Offer], offer)


static func of(offer: CoreTypes.Offer) -> String:
	return "menu " + offer.action


func _compose() -> void:
	UI.clear(self)
	if _asked:
		_ask(_asked)
		return
	var first: Button = null
	for offer in _offers:
		if offer.command == null:
			continue
		var button := UI.button(offer.label, "Quiet", _take.bind(offer), 32)
		button.name = offer.action
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		button.set_meta("focus_key", of(offer))
		button.disabled = offer.refused_text != null
		button.tooltip_text = "" if offer.refused_text == null else str(offer.refused_text)
		button.add_theme_color_override("font_color",
			Tokens.c("bad_text") if offer.action in [CoreTypes.Action.DELETE, CoreTypes.Action.REMOVE]
			else Tokens.c("text"))
		# Inside the button: a ring around it would be cut off by the menu.
		button.add_theme_stylebox_override("focus",
			ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("accent"), 6, 2))
		if offer.action == CoreTypes.Action.DELETE and first:
			add_child(UI.rule())
		add_child(button)
		if not first:
			first = button
	if first:
		# Held, so that the arrows work at once; the ring shows with the first of them.
		first.ready.connect(first.grab_focus.bind(true))


func _ask(offer: CoreTypes.Offer) -> void:
	var yes := UI.button(offer.label, "Primary", func() -> void: picked.emit(offer.command), 32)
	yes.name = "Yes"
	var no := UI.button("Cancel", "", func() -> void:
		if _offers.is_empty():
			declined.emit()
			return
		_asked = null
		_compose(), 32)
	no.name = "No"
	add_child(UI.margin(UI.paragraph(str(offer.confirm_text), "", 1.4), 6, 4))
	add_child(UI.flow(8, [yes, no]))
	no.ready.connect(no.grab_focus)


func _take(offer: CoreTypes.Offer) -> void:
	if offer.confirm_text != null:
		_asked = offer
		_compose()
	else:
		picked.emit(offer.command)
