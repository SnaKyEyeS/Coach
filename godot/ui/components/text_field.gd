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
	edit.text_submitted.connect(func(_text: String) -> void: commit())
	edit.focus_exited.connect(commit)
	add_child(edit)


## What has been typed and not yet given, or null. Taken by a screen that is
## about to be made anew, so that leaving the field then does not give it half
## typed; `resume` puts it back.
func hold() -> Variant:
	if edit.text.strip_edges() == _was:
		return null
	_was = edit.text.strip_edges()
	return edit.text


## Has `value` again in the place of what was typed, with nothing to give.
func take_back(value: String) -> void:
	edit.text = value
	edit.caret_column = value.length()
	_was = value.strip_edges()


func resume(typed: String) -> void:
	edit.text = typed
	edit.caret_column = typed.length()
	# Whatever is in it now is still to be given.
	_was = "\n"


func commit() -> void:
	var now := edit.text.strip_edges()
	if now != _was and edit.is_inside_tree():
		_was = now
		committed.emit(now)
