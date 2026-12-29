class_name TitleSwitch
extends HFlowContainer
## Several pages named side by side where a page's title stands, in the title's
## type: the current one in full ink with a thin line under it, the others muted.
## Names that do not fit on one line go on to the next. It knows nothing of the
## pages: it says which name was chosen.

signal chosen(id: String)


## Each entry begins with its id and its name; what follows is not read.
## `size` names the type where a page's title is too large, as in a drawer's
## head; `gap` is between the names.
func _init(entries: Array, current: String, size := "", gap := 24) -> void:
	add_theme_constant_override("h_separation", gap)
	add_theme_constant_override("v_separation", 8)
	for entry: Array in entries:
		var id: String = entry[0]
		var button := UI.button(entry[1], "PageTitleCurrent" if id == current else "PageTitle",
			func() -> void:
				if id != current:
					chosen.emit(id), 0)
		# The top bar may have a button of the same words.
		button.set_meta("focus_key", "title " + id)
		if size:
			button.add_theme_font_size_override("font_size", Tokens.size(size))
		add_child(button)
