class_name CloseQuestion
extends Control
## Asked when the window is closed in a ride: it goes on without the window, or
## it ends first, by what the core offers. Provisional until the owner has
## decided what closing means.

signal cancelled
signal close_wanted

## The workout is over and waits to be saved or discarded.
var is_finished := false
## An end has been asked of the core: the window closes when the ride is over.
var is_busy := false

var _core: CoreProxy
var _centre := CenterContainer.new()


func _init(core: CoreProxy, finished: bool) -> void:
	_core = core
	is_finished = finished
	set_anchors_preset(Control.PRESET_FULL_RECT)
	var dim := ColorRect.new()
	dim.color = Tokens.c("scrim")
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(dim)
	_centre.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(_centre)


func _ready() -> void:
	var offered := _offers([CoreTypes.Action.SAVE])
	var can_save := not offered.is_empty() and offered[0].refused_text == null
	# A ride that cannot be saved can still be ended.
	if is_finished or not can_save:
		offered = _offers([CoreTypes.Action.SAVE, CoreTypes.Action.DISCARD])
	var bar := OfferBar.new(offered, _core, "", {}, true, _answered).stacked(Tokens.TARGET_LARGE,
		CoreTypes.Action.SAVE if is_finished else "")
	bar.sending.connect(_on_sending)
	var cancel := ["Cancel", "Quiet", func() -> void: cancelled.emit()]
	if is_finished:
		_show("The ride is not saved yet", "The workout is over. The window closes once that is settled.",
			[bar, _button(cancel)])
	else:
		var keep := ["Keep riding in the background", "Primary", func() -> void: close_wanted.emit()]
		_show("A ride is on", "It can go on without this window and be recorded; open Coach again to see it. If you end it here, the window closes once it is over.",
			[_button(keep), bar, _button(cancel)])


func _offers(actions: Array) -> Array[CoreTypes.Offer]:
	var offers: Array[CoreTypes.Offer] = []
	var set_up: Variant = _core.object("ride_setup").get("ride")
	if set_up:
		for offer in CoreTypes.RideSetup.new(set_up).offers:
			if offer.action in actions:
				offers.append(offer)
	return offers


func _on_sending(_action: String) -> void:
	is_busy = true
	for button: Button in _centre.find_children("*", "Button", true, false):
		button.disabled = true


func _answered(_action: String, result: Dictionary) -> void:
	# A refusal is in the notice strip.
	if not result.get("ok", false):
		cancelled.emit()


func _button(entry: Array) -> Button:
	return UI.button(entry[0], entry[1], entry[2], Tokens.TARGET_LARGE)


func _show(title: String, words: String, parts: Array) -> void:
	var heading := UI.label(title, "H1")
	heading.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var text := UI.paragraph(words, "Muted")
	text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var list := UI.vbox(12, [heading, text])
	for part: Control in parts:
		list.add_child(part)
	list.custom_minimum_size.x = 360
	_centre.add_child(UI.panel("Modal", list))
