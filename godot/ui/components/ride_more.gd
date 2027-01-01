class_name RideMore
extends Button
## What can be done with a saved ride itself, beside its cross: the core's offers
## to rename and to delete it, under "…". Where it offers only one of them, that
## is the button.

## A command of the core about the ride: it is deleted.
signal command_wanted(command: Variant)
## He renames it: a field has to take the name's place.
signal rename_wanted
## Its menu or question is up no longer.
signal closed

const WIDE := 250.0
const OWN := [CoreTypes.Action.RENAME, CoreTypes.Action.DELETE]

var _offers: Array[CoreTypes.Offer] = []
var _list: HangList


## The ride's offers that are of this button; nothing to show without any.
func _init(ride: Dictionary) -> void:
	name = "More"
	theme_type_variation = "Quiet"
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	set_meta("focus_key", "ride more")
	for offer: Dictionary in ride.get("offers", []):
		if offer.action in OWN:
			_offers.append(CoreTypes.Offer.new(offer))
	visible = not _offers.is_empty()
	if _offers.size() == 1:
		var offer := _offers[0]
		text = offer.label
		disabled = offer.refused_text != null
		tooltip_text = "" if offer.refused_text == null else str(offer.refused_text)
	else:
		text = "…"
		accessibility_name = "More"
		add_theme_font_size_override("font_size", 22)
		custom_minimum_size = Vector2(Tokens.TARGET, 0)
	pressed.connect(_press)


func is_open() -> bool:
	return is_instance_valid(_list) and not _list.is_queued_for_deletion()


func _press() -> void:
	if is_open():
		_list.close()
		return
	if _offers.size() > 1:
		_hang(OfferMenu.new(_offers, null, [CoreTypes.Action.RENAME]))
	elif _offers[0].confirm_text != null:
		_hang(OfferMenu.question(_offers[0]))
	elif _offers[0].command == null:
		rename_wanted.emit()
	else:
		command_wanted.emit(_offers[0].command)


func _hang(menu: OfferMenu) -> void:
	_list = HangList.new(self, UI.margin(menu, 6, 6), WIDE)
	_list.name = "RideMenu"
	menu.picked.connect(func(command: Variant) -> void:
		_list.close()
		command_wanted.emit(command))
	menu.needs.connect(func(_action: String) -> void:
		_list.close()
		rename_wanted.emit())
	menu.declined.connect(_list.close)
	_list.closed.connect(func() -> void: closed.emit())
	add_child(_list)
