class_name ServiceRows
extends VBoxContainer
## Where a saved ride stands with each service, a row each, all of one grammar:
## whose, how far (a mark and the core's words), and what can be done, the row's
## offer or its page. The rows are the core's (`services` and `local_row` of the
## ride). Every row is as high and its columns as wide as the others, so a row
## whose state changes moves nothing.

## A row's offer, to be sent as it is.
signal command_wanted(command: Variant)
## A row's page, to be opened in the browser.
signal open_wanted(url: String)

const LABEL := 92.0
const MARK := 22.0
## The least the core's words get; a longer state takes two lines.
const STATE := 140.0
const ACTION := Vector2(176, Tokens.TARGET)


## `services` as the core lists them. A last row stands for the ride as it is kept
## here (`local`, {} while the core has none): with `done`, the page's way out,
## that is its action; without, the row is there where the core offers something
## for it.
func _init(services: Array, local: Variant = null, done: Button = null) -> void:
	name = "ServiceRows"
	add_theme_constant_override("separation", 8)
	for row: Dictionary in services:
		add_child(_row(row, _action(row)))
	if done != null:
		done.custom_minimum_size = ACTION
		add_child(_row(local if local is Dictionary else {}, done))
	elif local is Dictionary and local.get("offer") is Dictionary:
		add_child(_row(local, _action(local)))


func _row(row: Dictionary, action: Control) -> Control:
	var whose := UI.label(Format.text(row, "name"), "Muted")
	whose.custom_minimum_size = Vector2(LABEL, ACTION.y)
	whose.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	var mark := CenterContainer.new()
	mark.custom_minimum_size = Vector2(MARK, ACTION.y)
	var status := Format.text(row, "status")
	if status == "working":
		mark.add_child(WorkingDots.new())
	elif status:
		var colour: String = {"good": "good", "trouble": "warning"}.get(status, "muted")
		mark.add_child(DeviceStatus.Dot.new(Tokens.c(colour), status == "none"))
	var box := UI.hbox(12, [whose, UI.hbox(6, [mark, _state(Format.text(row, "state_text"), status)]), action])
	box.name = "Row " + Format.text(row, "service", "local")
	UI.expand(box.get_child(1))
	return box


func _state(text: String, status: String) -> Label:
	var words := UI.label(text)
	words.name = "State"
	words.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	words.max_lines_visible = 2
	words.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	words.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	words.custom_minimum_size = Vector2(STATE, ACTION.y)
	# Two lines are as high as a row.
	words.add_theme_constant_override("line_spacing", -2)
	UI.expand(words)
	if status == "trouble":
		words.add_theme_color_override("font_color", Tokens.c("warning"))
	# What two lines do not hold is read by pointing at it.
	words.mouse_filter = Control.MOUSE_FILTER_PASS
	words.resized.connect(func() -> void:
		words.tooltip_text = text if words.get_line_count() > 2 else "")
	return words


## The row's one offer, else its page, else the room of either.
func _action(row: Dictionary) -> Control:
	var offer: Variant = row.get("offer")
	var page := Format.text(row, "link_url")
	var button: Button
	if offer is Dictionary:
		button = UI.button(str(offer.label), "", func() -> void: command_wanted.emit(offer.command))
		button.disabled = offer.refused_text != null
		button.tooltip_text = Format.text(offer, "refused_text")
	elif page:
		button = UI.button(Format.text(row, "link_text"), "Quiet", func() -> void: open_wanted.emit(page))
	else:
		var room := Control.new()
		room.custom_minimum_size = ACTION
		return room
	button.custom_minimum_size = ACTION
	# The same whatever it holds now, so that the keyboard stays with the row.
	button.set_meta("focus_key", "row " + Format.text(row, "service"))
	return button
