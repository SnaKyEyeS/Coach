class_name Popover
extends Control
## A dialog above a darkened page, in the middle of the window, at most `width`
## wide; or, as a menu, under the button that opened it, the page left as it is
## (`drop_from`). Escape and a click beside it close it. The keyboard is in it
## while it is up: on what its content chooses, else on the box itself, from
## which Tab and the arrows go to the first or the last control; neither leads
## out of it. Who had the keyboard before gets it back (see `Shell`).

## A click beside it; the shell closes it then.
signal close_requested
## It has been closed, however that came about.
signal closed

## The least room left above and below; a taller content scrolls.
const EDGE := 12.0
## The room around the content, inside what scrolls and so would cut it, for the
## ring of what has the keyboard and for the outlines of fields at the content's
## edge (`ThemeBuilder.focus_ring` reaches this far). The box's padding is this
## much smaller, so the content stands where it did.
const RING := 4
## The meta by which a content asks to be another width than the pop-up's; 0
## for the pop-up's own.
const WIDTH := "popover_width"

var _panel := PanelContainer.new()
var _scroll := ScrollContainer.new()
var _width := 960.0
var _scrim := Button.new()
## What stays above and below what scrolls; null if nothing does.
var _above: MarginContainer
var _below: MarginContainer
## The dialog's top, once it is to stay there; negative: in the middle.
var _stays_at := -1.0
## The room beside the content is the same with a scroll bar and without.
var _is_steady := false
## Where the menu's right edge and top go; `Vector2.INF` for a dialog.
var _corner := Vector2.INF
## Keeps the content clear of the scroll bar while there is one.
var _gutter := MarginContainer.new()
## Where the keyboard was in here last.
var _had: Control


func _init(content: Control, width := 960.0) -> void:
	_width = width
	set_anchors_preset(Control.PRESET_FULL_RECT)
	_scrim.set_anchors_preset(Control.PRESET_FULL_RECT)
	_scrim.focus_mode = Control.FOCUS_NONE
	var dim := ThemeBuilder.box(Tokens.c("scrim"), Color.TRANSPARENT, 0)
	for state in ["normal", "hover", "pressed"]:
		_scrim.add_theme_stylebox_override(state, dim)
	_scrim.pressed.connect(func() -> void: close_requested.emit())
	_scrim.name = "Scrim"
	add_child(_scrim)
	_panel.theme_type_variation = "PopModal"
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_gutter.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	for side in ["left", "top", "right", "bottom"]:
		_gutter.add_theme_constant_override("margin_" + side, RING)
	_scroll.add_child(_gutter)
	ShownRings.on(_scroll)
	_add(content)
	_panel.add_child(_scroll)
	_panel.name = "Panel"
	_panel.focus_mode = Control.FOCUS_CLICK
	add_child(_panel)
	# In another window it is put anew.
	resized.connect(func() -> void: _stays_at = -1.0)
	resized.connect(_place)


func _ready() -> void:
	_place.call_deferred()
	get_viewport().gui_focus_changed.connect(_on_focus)
	# After the content has said where it wants it.
	_take_focus.call_deferred()


func _holds(control: Control) -> bool:
	return control != null and (control == _panel or _panel.is_ancestor_of(control))


func _take_focus() -> void:
	if is_inside_tree() and not _holds(get_viewport().gui_get_focus_owner()):
		_panel.grab_focus()


## The keyboard that has strayed to the page behind is brought back.
func _on_focus(control: Control) -> void:
	if _holds(control):
		_had = control
	else:
		_bring_back.call_deferred()


func _bring_back() -> void:
	if not is_inside_tree() or is_queued_for_deletion() or _holds(get_viewport().gui_get_focus_owner()):
		return
	if is_instance_valid(_had) and _had.is_visible_in_tree():
		_had.grab_focus()
	else:
		_panel.grab_focus()


## Tab goes round inside: past the last control comes the first. From the box
## the arrows lead in as well.
func _input(event: InputEvent) -> void:
	var on_box := get_viewport().gui_get_focus_owner() == _panel
	var forwards := event.is_action_pressed("ui_focus_next", true, true) \
		or on_box and (event.is_action_pressed("ui_down", true) or event.is_action_pressed("ui_right", true))
	var backwards := event.is_action_pressed("ui_focus_prev", true, true) \
		or on_box and (event.is_action_pressed("ui_up", true) or event.is_action_pressed("ui_left", true))
	if not forwards and not backwards:
		return
	var all := _panel.find_children("*", "Control", true, false).filter(func(one: Control) -> bool:
		return one.focus_mode == Control.FOCUS_ALL and one.is_visible_in_tree() and not one is ScrollBar \
			and not (one is BaseButton and (one as BaseButton).disabled))
	get_viewport().set_input_as_handled()
	if all.is_empty():
		return
	var focus := get_viewport().gui_get_focus_owner()
	var at := all.find(focus)
	var to := 0 if forwards else all.size() - 1
	if at >= 0:
		to = posmod(at + (1 if forwards else -1), all.size())
	(all[to] as Control).grab_focus()


## Escape, for a content that has something of its own to take back first: true
## if it did, and the pop-up stays.
func escape() -> bool:
	return false


## Puts `head` above what scrolls: a title and its cross are then always whole,
## however little room there is.
func set_head(head: Control) -> void:
	_above = _pin(head, "top")
	_above.get_parent().move_child(_above, 0)


## Puts `foot` below what scrolls, to be whole as `set_head`'s is.
func set_foot(foot: Control) -> void:
	_below = _pin(foot, "bottom")


func _pin(part: Control, edge: String) -> MarginContainer:
	var holder := MarginContainer.new()
	for side: String in ["left", edge, "right"]:
		holder.add_theme_constant_override("margin_" + side, RING)
	holder.add_child(part)
	part.minimum_size_changed.connect(_place)
	if _scroll.get_parent() == _panel:
		var box := VBoxContainer.new()
		box.add_theme_constant_override("separation", 0)
		_panel.remove_child(_scroll)
		_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
		box.add_child(_scroll)
		_panel.add_child(box)
	_scroll.get_parent().add_child(holder)
	return holder


## For a content that changes under the pointer: its width never changes with
## what is in it.
func steady() -> void:
	_is_steady = true
	_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE


## Keeps the dialog's top where it is now, whatever grows or shrinks in it.
func stay() -> void:
	_stays_at = _panel.position.y


## Hangs it as a menu whose top right corner is at `corner`.
func drop_from(corner: Vector2) -> void:
	_corner = corner
	_panel.theme_type_variation = "PopMenu"
	for state in ["normal", "hover", "pressed"]:
		_scrim.add_theme_stylebox_override(state, StyleBoxEmpty.new())


## Puts `content` in the place of what was there; the keyboard stays where it
## was, and so does what is scrolled.
func set_content(content: Control) -> void:
	var held: KeptFocus.Held = KeptFocus.hold(self) if is_inside_tree() else null
	var scrolled := _scroll.scroll_vertical
	UI.clear(_gutter)
	_add(content)
	# Where it was is gone: the box has it, so that it does not leave the pop-up.
	if held and not KeptFocus.give_back(self, held):
		_panel.grab_focus()
	_place.call_deferred()
	# After placing: the focus taken above would scroll an unplaced content.
	_scroll.set_deferred("scroll_vertical", scrolled)


func _add(content: Control) -> void:
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.minimum_size_changed.connect(_place)
	# A text that wraps anew may change the least height without saying so in
	# time; what is laid out taller says it always, and the box follows.
	content.resized.connect(_place_later)
	_gutter.add_child(content)


func panel_rect() -> Rect2:
	return _panel.get_rect()


func _place_later() -> void:
	_place.call_deferred()


func _place() -> void:
	if _gutter.get_child_count() == 0 or size.x <= 0:
		return
	var content: Control = _gutter.get_child(0)
	var asked: float = content.get_meta(WIDTH, 0.0)
	var wide := minf(asked if asked > 0.0 else _width, size.x * 0.94)
	var padding := _panel.get_theme_stylebox("panel").get_minimum_size().y
	var tall := content.get_combined_minimum_size().y + 2 * RING + padding
	for pinned: Control in [_above, _below]:
		if pinned:
			tall += pinned.get_combined_minimum_size().y
	var high := minf(tall, size.y - 2.0 * EDGE)
	_panel.position = ((size - Vector2(wide, high)) / 2.0).round()
	if _stays_at >= 0.0:
		high = minf(tall, size.y - _stays_at - EDGE)
		_panel.position.y = _stays_at
	if _corner != Vector2.INF:
		high = minf(tall, size.y - _corner.y - EDGE)
		_panel.position = Vector2(clampf(_corner.x - wide, EDGE, maxf(EDGE, size.x - wide - EDGE)),
			_corner.y).round()
	_panel.size = Vector2(wide, high)
	var is_cut := tall > _panel.size.y and not _is_steady
	_gutter.add_theme_constant_override("margin_right", RING + (14 if is_cut else 0))
