class_name NoticeStrip
extends MarginContainer
## What the rider should know, on whatever screen he is: the core's notices and
## the interface's own, the urgent ones first. Every urgent one is shown; of the
## others the newest two, the rest as each is put away. It lies over the page
## (see `Shell`): what only passes goes to the bar at the foot instead.

signal dismissed(key: Variant)

## How many that are not urgent are shown at once.
const OTHERS := 2


func _init() -> void:
	name = "Notices"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	for side in ["left", "right"]:
		add_theme_constant_override("margin_" + side, 24)
	visible = false


## `entries` are `{key, text, urgent}`, newest first; a `key` of null cannot be
## put away. `actions`, if any, are buttons as `[label, style, callable]`.
func show_entries(entries: Array) -> void:
	UI.clear(self)
	visible = not entries.is_empty()
	if entries.is_empty():
		return
	var urgent := entries.filter(func(e: Dictionary) -> bool: return e.urgent)
	var others := entries.filter(func(e: Dictionary) -> bool: return not e.urgent)
	var list := UI.vbox(6)
	for entry: Dictionary in urgent + others.slice(0, OTHERS):
		list.add_child(_row(entry))
	if others.size() > OTHERS:
		list.add_child(UI.label("%d more" % (others.size() - OTHERS), "SmallMuted"))
	var margin := UI.margin(list, 0, 8, 0, 0)
	margin.mouse_filter = Control.MOUSE_FILTER_IGNORE
	list.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(margin)


func _row(entry: Dictionary) -> Control:
	var words := UI.paragraph(entry.text, "", 1.3)
	if entry.urgent:
		words.add_theme_color_override("font_color", Tokens.c("bad_text"))
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var row := UI.hbox(12, [words])
	for action: Array in entry.get("actions", []):
		var button := UI.button(action[0], action[1], action[2])
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(button)
	if entry.key != null:
		var away := SignButton.cross("Dismiss", func() -> void: dismissed.emit(entry.key),
			SignButton.LINE)
		away.set_meta("focus_key", "dismiss %s" % entry.key)
		away.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(away)
	return UI.panel("Banner", row)
