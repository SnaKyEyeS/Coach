class_name FolderField
extends HBoxContainer
## A folder: it is never typed. Its path is shown, cut in the middle when it is long
## (the whole in the tooltip), a button asks for another with the computer's own
## dialog and, once one is set, a second one clears it.

signal asked
signal cleared

const WIDTH := 260.0

var path := ""
var shown := Label.new()


## `words` is what is said of `value`, which is empty if none is set.
func _init(value: String, words: String, key: String) -> void:
	add_theme_constant_override("separation", 10)
	path = value
	shown.theme_type_variation = "Muted" if path.is_empty() else ""
	shown.text = words
	shown.clip_text = true
	shown.custom_minimum_size = Vector2(WIDTH, Tokens.TARGET)
	shown.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	shown.tooltip_text = path
	shown.mouse_filter = Control.MOUSE_FILTER_PASS
	shown.resized.connect(_fit)
	shown.theme_changed.connect(_fit)
	add_child(shown)
	_add("Choose…", key + " choose", asked)
	if not path.is_empty():
		_add("Clear", key + " clear", cleared)


func _add(words: String, key: String, told: Signal) -> void:
	var button := UI.button(words, "", func() -> void: told.emit())
	button.set_meta("focus_key", key)
	button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	add_child(button)


func _fit() -> void:
	if path.is_empty() or shown.size.x <= 0:
		return
	var font := shown.get_theme_font("font")
	var size_px := shown.get_theme_font_size("font_size")
	var fits := func(text: String) -> bool:
		return font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, size_px).x <= shown.size.x
	shown.text = cut_middle(path, fits)


## `text` with as much of both ends as `fits` takes, around an ellipsis.
static func cut_middle(text: String, fits: Callable) -> String:
	if fits.call(text):
		return text
	var least := 0
	var most := text.length() - 1
	while least < most:
		var kept := (least + most + 1) / 2
		if fits.call(_ends(text, kept)):
			least = kept
		else:
			most = kept - 1
	return _ends(text, least)


static func _ends(text: String, kept: int) -> String:
	var head := kept / 2
	return text.left(head) + "…" + text.right(kept - head)
