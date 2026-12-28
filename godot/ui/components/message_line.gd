class_name MessageLine
extends PanelContainer
## A message in one line, for the bar at the foot: the first of those waiting,
## cut with an ellipsis where it does not fit and whole as its tooltip, how many
## wait behind it, its answers if it asks something and the way to put it away.
## It lies in room that is there anyway, so nothing moves when it comes or goes.
##
## `entries` are those of `NoticeStrip.show_entries`, the one to show first.

signal dismissed(key: Variant)

## Low enough that the bar is no taller with it than without.
const BUTTON := 24.0

var _words: Label
var _more: Label
## Of what is shown, all but its words: a change of the words alone, as a
## progress, leaves the buttons and the keyboard on them as they are.
var _shown: Array = []


func _init() -> void:
	name = "MessageLine"
	visible = false


func show_entries(entries: Array) -> void:
	visible = not entries.is_empty()
	if entries.is_empty():
		_shown = []
		UI.clear(self)
		return
	var entry: Dictionary = entries[0]
	var actions: Array = entry.get("actions", [])
	var shape := [entry.key, entry.urgent, actions.map(func(one: Array) -> String: return one[0]),
		entries.size() > 1, Tokens.dark,
		# What a button does goes with what is said.
		"" if actions.is_empty() else entry.text]
	if shape != _shown:
		_shown = shape
		_build(entry, actions)
	_words.text = entry.text
	_words.tooltip_text = entry.text
	_more.text = "+%d" % (entries.size() - 1)


func _build(entry: Dictionary, actions: Array) -> void:
	UI.clear(self)
	# Opaque: in a narrow window it lies over the end of the devices.
	add_theme_stylebox_override("panel", ThemeBuilder.box(Tokens.c("bg"), Color.TRANSPARENT, 0))
	_words = UI.label("", "Small")
	_words.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_words.clip_text = true
	# Beside its answers, or in the middle where it has none.
	_words.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER if actions.is_empty() and entry.key == null \
		else HORIZONTAL_ALIGNMENT_RIGHT
	_words.mouse_filter = Control.MOUSE_FILTER_PASS
	if entry.urgent:
		_words.add_theme_color_override("font_color", Tokens.c("bad_text"))
	UI.expand(_words)
	_more = UI.label("", "SmallMuted")
	_more.visible = _shown[3]
	var row := UI.hbox(8, [_words, _more])
	for action: Array in actions:
		row.add_child(UI.button(action[0], action[1], action[2], BUTTON))
	if entry.key != null:
		var key: Variant = entry.key
		var away := UI.icon_button("×", "Dismiss", func() -> void: dismissed.emit(key))
		away.custom_minimum_size = Vector2(BUTTON, BUTTON)
		away.set_meta("focus_key", "dismiss %s" % key)
		row.add_child(away)
	for child: Control in row.get_children():
		child.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	add_child(row)
