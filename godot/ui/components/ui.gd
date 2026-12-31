class_name UI
## Short ways to make the controls every screen is made of. Looks come from the
## theme (`ThemeBuilder`), by variation name.


static func label(text: String, variation := "") -> Label:
	var node := Label.new()
	node.text = text
	node.theme_type_variation = variation
	return node


## A label that wraps; `line` is the line height as a multiple of the size.
static func paragraph(text: String, variation := "", line := 1.45) -> Label:
	var node := label(text, variation)
	node.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	node.custom_minimum_size.x = 20
	node.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	node.ready.connect(func() -> void:
		var size := node.get_theme_font_size("font_size")
		var font := node.get_theme_font("font")
		node.add_theme_constant_override("line_spacing", maxi(0, int(round(size * line - font.get_height(size))))))
	return node


## A small upper-case heading.
static func caps(text: String) -> Label:
	return label(text.to_upper(), "Caps")


static func button(text: String, variation := "", pressed := Callable(), height := Tokens.TARGET) -> Button:
	var node := Button.new()
	node.text = text
	node.theme_type_variation = variation
	node.custom_minimum_size.y = height
	node.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	node.set_meta("focus_key", text)
	if pressed.is_valid():
		node.pressed.connect(pressed)
	return node


## Whether there is no Claude Code on this computer, by the `system` area: then
## nothing of the coach's is promised outside its own pane.
static func has_no_claude(system: Dictionary) -> bool:
	return str(system.get("coach_state", "")) == "not_installed"


## `button`, one that asks the coach: with no Claude Code it is not the leading
## one, is not to be pressed, and says why.
static func asks_coach(button: Button, system: Dictionary) -> Button:
	if button and has_no_claude(system):
		button.disabled = true
		button.theme_type_variation = ""
		button.tooltip_text = str(system.get("coach_text", ""))
	return button


## A square button that holds one sign.
static func icon_button(sign_text: String, name_of: String, pressed: Callable, size := 18,
		variation := "Quiet") -> Button:
	var node := button(sign_text, variation, pressed)
	node.custom_minimum_size = Vector2(Tokens.TARGET, Tokens.TARGET)
	node.add_theme_font_size_override("font_size", size)
	node.tooltip_text = name_of
	node.set_meta("focus_key", name_of)
	return node


## The computer's own dialog to open one file; `chosen` gets its path. The caller
## adds it to the tree and pops it up.
static func file_dialog(title: String, filters: PackedStringArray, chosen: Callable) -> FileDialog:
	var node := FileDialog.new()
	node.title = title
	node.use_native_dialog = true
	node.access = FileDialog.ACCESS_FILESYSTEM
	node.file_mode = FileDialog.FILE_MODE_OPEN_FILE
	node.filters = filters
	node.file_selected.connect(chosen)
	return node


## As `file_dialog`, for several files at once: `chosen` gets their paths.
static func files_dialog(title: String, filters: PackedStringArray, chosen: Callable) -> FileDialog:
	var node := file_dialog(title, filters, func(_path: String) -> void: pass)
	node.file_mode = FileDialog.FILE_MODE_OPEN_FILES
	node.files_selected.connect(chosen)
	return node


## As `file_dialog`, for a folder, opening at `current` if that is one: `chosen` gets
## its path.
static func folder_dialog(title: String, current: String, chosen: Callable) -> FileDialog:
	var node := file_dialog(title, PackedStringArray(), func(_path: String) -> void: pass)
	node.file_mode = FileDialog.FILE_MODE_OPEN_DIR
	node.dir_selected.connect(chosen)
	if not current.is_empty() and DirAccess.dir_exists_absolute(current):
		node.current_dir = current
	return node


## A one-line field that keeps the keyboard by `key` when its screen is made anew.
static func line_edit(key: String, value := "") -> LineEdit:
	var field := LineEdit.new()
	field.text = value
	field.custom_minimum_size.y = Tokens.TARGET
	field.set_meta("focus_key", key)
	return field


## A control under its name. `TextField` is the field that says when it was changed.
static func labelled(named: String, control: Control) -> VBoxContainer:
	return vbox(4, [label(named, "SmallMuted"), control])


static func vbox(gap: int, children: Array = []) -> VBoxContainer:
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", gap)
	for child in children:
		if child:
			box.add_child(child)
	return box


static func hbox(gap: int, children: Array = []) -> HBoxContainer:
	var box := HBoxContainer.new()
	box.add_theme_constant_override("separation", gap)
	for child in children:
		if child:
			box.add_child(child)
	return box


## The first row of a page: its title, with what belongs to it, at the left
## (`at_start`), and its buttons at the right end (`at_end`).
static func page_heading(at_start: Array, at_end: Array) -> HBoxContainer:
	var row := hbox(10, at_start + [expand(Control.new())] + at_end)
	for child: Control in row.get_children():
		child.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return row


static func flow(gap: int, children: Array = []) -> HFlowContainer:
	var box := HFlowContainer.new()
	box.add_theme_constant_override("h_separation", gap)
	box.add_theme_constant_override("v_separation", gap)
	for child in children:
		if child:
			box.add_child(child)
	return box


static func margin(child: Control, left: int, top: int, right := -1, bottom := -1) -> MarginContainer:
	var node := MarginContainer.new()
	node.add_theme_constant_override("margin_left", left)
	node.add_theme_constant_override("margin_top", top)
	node.add_theme_constant_override("margin_right", left if right < 0 else right)
	node.add_theme_constant_override("margin_bottom", top if bottom < 0 else bottom)
	node.add_child(child)
	return node


static func panel(variation: String, child: Control) -> PanelContainer:
	var node := PanelContainer.new()
	node.theme_type_variation = variation
	node.add_child(child)
	return node


## A card with its caps heading and its content under it.
static func card(heading: String, children: Array, gap := 12, variation := "Card") -> PanelContainer:
	var all := [caps(heading)] if heading else []
	return panel(variation, vbox(gap, all + children))


static func expand(node: Control, ratio := 1.0) -> Control:
	node.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	node.size_flags_stretch_ratio = ratio
	return node


## As `expand`, downwards.
static func expand_down(node: Control) -> Control:
	node.size_flags_vertical = Control.SIZE_EXPAND_FILL
	return node


static func spacer() -> Control:
	var node := Control.new()
	node.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	node.size_flags_vertical = Control.SIZE_EXPAND_FILL
	node.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return node


static func rule(vertical := false, token := "line") -> ColorRect:
	var node := TokenRect.new(token)
	node.custom_minimum_size = Vector2(1, 0) if vertical else Vector2(0, 1)
	node.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return node


static func scroll(child: Control, horizontal := false) -> ScrollContainer:
	var node := ScrollContainer.new()
	node.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO if horizontal else ScrollContainer.SCROLL_MODE_DISABLED
	child.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	node.add_child(child)
	ShownRings.on(node)
	return node


static func clear(node: Node) -> void:
	for child in node.get_children():
		node.remove_child(child)
		child.queue_free()
