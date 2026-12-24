class_name CloseQuestion
extends Control
## Asked when the window is closed in a ride: it goes on without the window, or
## it ends first. Provisional until the owner has decided what closing means.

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
	if is_finished:
		_ask("The ride is not saved yet", "The workout is over.", [
			["Save and close", "Primary", _end.bind("save")],
			["Discard", "", _ask_discard],
			["Cancel", "Quiet", func() -> void: cancelled.emit()]])
	else:
		_ask("A ride is on", "It can go on without this window and be recorded; open Coach again to see it.", [
			["Keep riding in the background", "Primary", func() -> void: close_wanted.emit()],
			["End and save", "", _end.bind("save")],
			["Cancel", "Quiet", func() -> void: cancelled.emit()]])


func _ask_discard() -> void:
	_ask("Discard this ride?", "It is deleted and cannot be brought back.", [
		["Discard for good", "", _end.bind("discard")],
		["Cancel", "Primary", func() -> void: cancelled.emit()]])


func _end(action: String) -> void:
	is_busy = true
	for button: Button in _centre.find_children("*", "Button", true, false):
		button.disabled = true
	var result: Dictionary = await _core.act("act", {"action": action})
	# A refusal is in the notice strip.
	if not result.get("ok", false):
		cancelled.emit()


func _ask(title: String, words: String, buttons: Array) -> void:
	UI.clear(_centre)
	var heading := UI.label(title, "H1")
	heading.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var text := UI.paragraph(words, "Muted")
	text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	var list := UI.vbox(12, [heading, text])
	for entry in buttons:
		list.add_child(UI.button(entry[0], entry[1], entry[2], 46))
	list.custom_minimum_size.x = 360
	_centre.add_child(UI.panel("Modal", list))
