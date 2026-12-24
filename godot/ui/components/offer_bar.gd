class_name OfferBar
extends VBoxContainer
## What the core offers to do, a button for each, in its words: the button sends
## the offer's command as it is. A refused one stands disabled with the core's
## sentence, the advised one and the chosen one are marked, and one that is to be
## confirmed asks first. Where a command needs something from the rider, the
## screen is told with `wanted`.

## The rider has to give something first: `action` is a word of `CoreTypes.Action`.
signal wanted(action: String)

var _offers: Array[CoreTypes.Offer]
var _core: CoreProxy
var _about := ""
var _asking: Dictionary
var _enabled := true
var _answered: Callable


## `about` tells apart the buttons of one bar from those of another: an address.
## `asking` keeps which question is open; a screen that is made anew gives the
## same one again. Without the core (`enabled` false) nothing can be pressed.
## `answered(action, result)` hears what the core said to a command: it is the
## screen's, since the bar may be gone by then.
func _init(offers: Array[CoreTypes.Offer], core: CoreProxy, about := "", asking := {},
		enabled := true, answered := Callable()) -> void:
	_offers = offers
	_core = core
	_about = about
	_asking = asking
	_enabled = enabled
	_answered = answered
	add_theme_constant_override("separation", 6)
	_compose()


## The name the keyboard and the tests know a button by.
static func key_of(offer: CoreTypes.Offer, about: String) -> String:
	var parts := PackedStringArray([offer.action])
	if offer.action == CoreTypes.Action.USE_AS:
		parts.append(offer.label)
	if about:
		parts.append(about)
	return " ".join(parts)


func _compose() -> void:
	var buttons := UI.flow(8)
	add_child(buttons)
	for offer in _offers:
		var key := key_of(offer, _about)
		var variation := "Primary" if offer.is_advised else "NavCurrent" if offer.is_chosen else ""
		var button := UI.button(offer.label, variation, _press.bind(offer))
		button.set_meta("focus_key", key)
		button.disabled = not _enabled or offer.refused_text != null
		# The one that already holds has nothing to send.
		if offer.is_chosen:
			button.mouse_default_cursor_shape = Control.CURSOR_ARROW
		buttons.add_child(button)
	for offer in _offers:
		for sentence: Variant in [offer.about_text, offer.refused_text]:
			if sentence != null:
				var line := UI.paragraph(str(sentence), "SmallMuted", 1.4)
				if offer.is_advised:
					line.add_theme_color_override("font_color", Tokens.c("warning"))
				add_child(line)
		if _asking.get(key_of(offer, _about), false):
			add_child(_question(offer))


func _question(offer: CoreTypes.Offer) -> Control:
	var key := key_of(offer, _about)
	var yes := UI.button(offer.label, "Primary", func() -> void:
		_asking.erase(key)
		_remake()
		_send(offer))
	yes.set_meta("focus_key", "yes " + key)
	var no := UI.button("Cancel", "", func() -> void:
		_asking.erase(key)
		_remake())
	no.set_meta("focus_key", "no " + key)
	return UI.vbox(6, [UI.paragraph(str(offer.confirm_text), "", 1.4), UI.flow(8, [yes, no])])


func _remake() -> void:
	UI.clear(self)
	_compose()


func _press(offer: CoreTypes.Offer) -> void:
	if offer.is_chosen:
		return
	if offer.confirm_text != null:
		_asking[key_of(offer, _about)] = true
		_remake()
	elif offer.command == null:
		wanted.emit(offer.action)
	else:
		_send(offer)


func _send(offer: CoreTypes.Offer) -> void:
	if offer.command == null:
		wanted.emit(offer.action)
	else:
		_carry_out(_core, offer.command, offer.action, _answered)


## Static, so that it hears the answer also when the page was made anew.
static func _carry_out(core: CoreProxy, command: Variant, action: String, answered: Callable) -> void:
	var result: Dictionary = await core.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", "The core refused the command.")))
	if answered.is_valid():
		answered.call(action, result)
