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


## Whether the coach is not installed, by the `system` area: then nothing of the
## coach's is promised outside its own pane and its page of the settings.
static func has_no_coach(system: Dictionary) -> bool:
	return str(system.get("coach_state", "")) == "not_installed"


## `button`, one that asks the coach (`Shell.ask_coach`): with none installed it is
## not the leading one and says why; pressed, it leads to where it is installed.
static func asks_coach(button: Button, system: Dictionary) -> Button:
	if button and has_no_coach(system):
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


## A list of what the core offers shows as chosen only what the core says is:
## what is picked in it is handed on, and the list goes back until the core's
## next state moves it. A refused choice is so never left standing.
static func core_list(list: OptionButton, picked: Callable) -> void:
	list.item_selected.connect(func(index: int) -> void:
		var chosen := int(list.get_meta("chosen", -1))
		list.select(chosen)
		if chosen < 0:
			list.text = str(list.get_meta("unchosen", ""))
		picked.call(index))


## Shows `index` as the core's choice in such a list; -1 for none, which then
## reads `unchosen`.
static func choose_item(list: OptionButton, index: int, unchosen := "") -> void:
	list.set_meta("chosen", index)
	list.set_meta("unchosen", unchosen)
	list.select(index)
	if index < 0:
		list.text = unchosen


## A list whose chosen name is cut with "…" where it is too long for it, and is
## then told whole when pointed at.
static func cut_list(list: OptionButton) -> void:
	list.fit_to_longest_item = false
	list.clip_text = true
	list.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	var say := func() -> void:
		var font := list.get_theme_font("font")
		var room := list.size.x - list.get_theme_stylebox("normal").get_minimum_size().x \
			- list.get_theme_icon("arrow").get_width() - list.get_theme_constant("arrow_margin")
		var wide := font.get_string_size(list.text, HORIZONTAL_ALIGNMENT_LEFT, -1,
			list.get_theme_font_size("font_size")).x
		list.tooltip_text = list.text if wide > room else ""
	list.draw.connect(say)


## A button as wide as the longest of the words it will carry, so that a change
## of its words moves nothing.
static func as_wide_as(button: Button, words: Array) -> void:
	button.ready.connect(func() -> void:
		var font := button.get_theme_font("font")
		var size := button.get_theme_font_size("font_size")
		var widest := 0.0
		for one: String in words:
			widest = maxf(widest, font.get_string_size(one, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x)
		button.custom_minimum_size.x = ceilf(widest + button.get_theme_stylebox("normal").get_minimum_size().x))


## `title`, to stand beside `button` at the top of a row: the middle of its first
## line and the button's are one, whatever their heights. Returns what is to be
## placed where the title would be; the button is placed at the row's top.
static func level(title: Label, button: Control) -> Control:
	var held := MarginContainer.new()
	held.add_child(title)
	held.size_flags_horizontal = title.size_flags_horizontal
	button.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	title.ready.connect(func() -> void:
		var down := (button.get_combined_minimum_size().y - title.get_line_height()) / 2.0
		held.add_theme_constant_override("margin_top", maxi(roundi(down), 0)))
	return held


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
