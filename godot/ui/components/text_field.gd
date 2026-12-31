class_name TextField
extends VBoxContainer
## A labelled field. `committed` comes when the rider has changed it and either
## pressed Enter or left it.

signal committed(text: String)
## The rider types again in a field that says why it refused.
signal refused_read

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


## Says why what was typed is refused, under the field and over what is below it:
## nothing moves. What was typed stays; typing takes the words away.
func refuse(why: String, typed: String) -> void:
	take_back(typed)
	var note := PanelContainer.new()
	note.name = "Refused"
	note.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Tokens.c("card_head"), Tokens.c("warning"), 6), 8, 5))
	var words := UI.paragraph(why, "Small", 1.3)
	words.add_theme_color_override("font_color", Tokens.c("warning"))
	note.add_child(words)
	note.z_index = 10
	note.mouse_filter = Control.MOUSE_FILTER_IGNORE
	edit.add_child(note)
	var place := func() -> void:
		var width := maxf(edit.size.x, 220.0)
		# A wrapped label measures its height at the width it has: given first.
		words.custom_minimum_size.x = width - 16.0
		note.position = Vector2(0, edit.size.y + 4)
		note.size = Vector2(width, 0)
	edit.resized.connect(place)
	note.minimum_size_changed.connect(place)
	place.call()
	edit.text_changed.connect(func(_text: String) -> void:
		refused_read.emit()
		note.queue_free(), CONNECT_ONE_SHOT)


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
