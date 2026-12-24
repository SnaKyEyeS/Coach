class_name TextField
extends VBoxContainer
## A labelled field. `committed` comes when the rider has changed it and either
## pressed Enter or left it.

signal committed(text: String)

var edit := LineEdit.new()
var _was := ""


func _init(label: String, value: String, key: String) -> void:
	add_theme_constant_override("separation", 6)
	add_child(UI.label(label, "SmallMuted"))
	_was = value
	edit.text = value
	edit.placeholder_text = "not set"
	edit.custom_minimum_size = Vector2(40, Tokens.TARGET)
	edit.tooltip_text = ""
	edit.set_meta("focus_key", key)
	edit.text_submitted.connect(func(_text: String) -> void: _commit())
	edit.focus_exited.connect(_commit)
	add_child(edit)


func _commit() -> void:
	var now := edit.text.strip_edges()
	if now != _was and edit.is_inside_tree():
		_was = now
		committed.emit(now)
