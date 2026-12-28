class_name DragMove
extends Control
## Lies over a page whose sessions can be dragged to another day. The page names
## the cards that can be picked up (`lift`) and the places that take them
## (`target`); what takes what, the words and the command come from the core
## through the page. While a card is carried this takes the drop and draws the
## days: those that take it, those that do not (washed out), the one under the
## pointer and where the card was. Afterwards it outlines the card that landed.

## How long a card is held over a week's bar before that week opens.
const HOLD_S := 0.6
## How near the top or bottom of the page the pointer scrolls it, and how fast.
const EDGE := 36.0
const SCROLL_PER_S := 600.0

var _shell: Shell
var _targets: Array[Target] = []
## The cards by what they stand for, for the outline of the one that landed.
var _cards := {}
var _held: Target
var _held_s := 0.0


## A place a card can be held over. `takes`, `above`, `below` and `drop` are
## given what is carried; a `bar` is not washed out and opens what it stands for
## when the card is held over it.
class Target:
	var node: Control
	## The one rectangle of the place where it is not all of the node, as a day
	## under its name: outlined, dashed, on every place that has it while it
	## takes the card, and with a stronger line under the pointer.
	var frame: Control
	## What it says while nothing is in it: it gives way to the card held over it.
	var rest: Control
	## The frame says where the carried card was: the card was all that was in it.
	var is_sole := false
	var is_bar := false
	var takes: Callable
	var is_origin: Callable
	## The words above the place and below the carried card; "" for none.
	var above := Callable()
	var below := Callable()
	var drop: Callable
	var hold := Callable()

	func _init(over: Control) -> void:
		node = over


func _init(shell: Shell) -> void:
	_shell = shell
	name = "DragMove"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_process(false)


## The page's content with this lying over it.
func over(content: Control) -> Control:
	var box := MarginContainer.new()
	box.size_flags_horizontal = content.size_flags_horizontal
	box.size_flags_vertical = content.size_flags_vertical
	box.add_child(content)
	box.add_child(self)
	return box


func target(place: Target) -> void:
	_targets.append(place)
	place.node.item_rect_changed.connect(queue_redraw)


## `card` stands for `key`, and can be picked up with `data` unless that is empty.
func lift(card: SessionCard, key: String, data: Dictionary) -> void:
	_cards[key] = card
	card.item_rect_changed.connect(queue_redraw)
	if data.is_empty():
		return
	var carried := data.duplicate()
	carried.id = key
	card.set_drag_forwarding(func(at: Vector2) -> Variant: return _pick_up(card, carried, at),
		Callable(), Callable())


func _ready() -> void:
	_shell.moved_changed.connect(queue_redraw)
	# The page may be made anew while a card is carried: a week was opened.
	if get_viewport().gui_is_dragging():
		_begin()


func _exit_tree() -> void:
	_shell.moved_changed.disconnect(queue_redraw)


func _pick_up(card: SessionCard, data: Dictionary, at: Vector2) -> Dictionary:
	_shell.forget_move()
	data.grab = at
	data.size = card.size
	card.set_drag_preview(_preview(card, at))
	return data


## The card itself, lifted, under the pointer where it was taken.
func _preview(card: SessionCard, at: Vector2) -> Control:
	var lifted := PanelContainer.new()
	var style := ThemeBuilder.box(Tokens.c("card"), Tokens.c("accent"), 8, 2)
	style.shadow_color = Color(0, 0, 0, 0.25)
	style.shadow_size = 14
	style.shadow_offset = Vector2(0, 4)
	lifted.add_theme_stylebox_override("panel", style)
	var copy := SessionCard.new(card.card)
	copy.focus_mode = Control.FOCUS_NONE
	lifted.add_child(copy)
	lifted.position = -at
	lifted.size = card.size
	var holder := Control.new()
	holder.add_child(lifted)
	return holder


## What is carried, if it is a session.
func _carried() -> Dictionary:
	var data: Variant = get_viewport().gui_get_drag_data() if is_inside_tree() else null
	return data if data is Dictionary and (data as Dictionary).has("move") else {}


func _notification(what: int) -> void:
	if what == NOTIFICATION_DRAG_BEGIN and is_inside_tree():
		_begin()
	elif what == NOTIFICATION_DRAG_END:
		mouse_filter = Control.MOUSE_FILTER_IGNORE
		set_process(false)
		_held = null
		for card: Control in _cards.values():
			card.modulate.a = 1.0
		for place in _targets:
			if place.rest:
				place.rest.modulate.a = 1.0
		queue_redraw()


func _begin() -> void:
	var data := _carried()
	if data.is_empty():
		return
	mouse_filter = Control.MOUSE_FILTER_STOP
	set_process(true)
	if _cards.has(data.id):
		(_cards[data.id] as Control).modulate.a = 0.0
	queue_redraw()


func _process(delta: float) -> void:
	var under := _under(get_local_mouse_position())
	if under != _held:
		_held = under
		_held_s = 0.0
	elif under and under.hold.is_valid():
		var before := _held_s
		_held_s += delta
		if before < HOLD_S and _held_s >= HOLD_S:
			under.hold.call(_carried())
	_scroll_at_the_edges(delta)
	queue_redraw()


func _scroll_at_the_edges(delta: float) -> void:
	var above: Node = get_parent()
	while above and not (above is ScrollContainer
			and (above as ScrollContainer).vertical_scroll_mode != ScrollContainer.SCROLL_MODE_DISABLED):
		above = above.get_parent()
	if not above:
		return
	var page := above as ScrollContainer
	var y := get_global_mouse_position().y
	var rect := page.get_global_rect()
	if y > rect.end.y - EDGE:
		page.scroll_vertical += ceili(SCROLL_PER_S * delta)
	elif y < rect.position.y + EDGE:
		page.scroll_vertical -= ceili(SCROLL_PER_S * delta)


func _rect_of(node: Control) -> Rect2:
	return Rect2(node.global_position - global_position, node.size)


func _under(point: Vector2) -> Target:
	for place in _targets:
		if _rect_of(place.node).has_point(point):
			return place
	return null


func _can_drop_data(at: Vector2, data: Variant) -> bool:
	var place := _under(at)
	return place != null and not _carried().is_empty() and place.takes.call(data)


func _drop_data(at: Vector2, data: Variant) -> void:
	_shell.carry_out(_under(at).drop.call(data))


## What is outlined of a place.
func rect_of(place: Target) -> Rect2:
	return _rect_of(place.frame if place.frame else place.node)


func _draw() -> void:
	var data := _carried()
	if data.is_empty():
		if _cards.has(_shell.moved_id()):
			Draw.rounded(self, _rect_of(_cards[_shell.moved_id()]).grow(1), Color.TRANSPARENT, 9,
				Tokens.c("accent"), 2)
		return
	var hovered := _under(get_local_mouse_position())
	var is_outlined := false
	for place in _targets:
		var rect := rect_of(place)
		var is_hovered: bool = place == hovered and not place.is_origin.call(data)
		var takes: bool = place.takes.call(data)
		if place.rest:
			place.rest.modulate.a = 0.0 if is_hovered and takes else 1.0
		if not place.is_bar:
			if place.is_origin.call(data):
				if place.frame:
					Draw.dashed_box(self, rect, Tokens.c("dashed"))
					is_outlined = place.is_sole
				continue
			if not takes:
				draw_rect(_rect_of(place.node), Color(Tokens.c("bg"), 0.65))
				continue
		if is_hovered and (takes or place.hold.is_valid()):
			Draw.rounded(self, rect, Color(Tokens.c("accent"), 0.1), 8, Tokens.c("accent"), 2)
		elif place.frame:
			Draw.dashed_box(self, rect, Color(Tokens.c("dashed"), 0.6))
	if _cards.has(data.id) and not is_outlined:
		Draw.dashed_box(self, _rect_of(_cards[data.id]), Tokens.c("dashed"))
	if not hovered or hovered.is_origin.call(data):
		return
	var rect := _rect_of(hovered.node)
	if hovered.above.is_valid():
		_tag(str(hovered.above.call(data)), Vector2(rect.get_center().x, rect.position.y - 4.0), true)
	if hovered.below.is_valid():
		var held: Vector2 = get_local_mouse_position() - data.grab
		_tag(str(hovered.below.call(data)),
			Vector2(held.x + data.size.x / 2.0, held.y + data.size.y + 10.0), false)


## A line of words in a box, centred on `at`, which is its bottom or its top;
## kept within the page.
func _tag(words: String, at: Vector2, is_above: bool) -> void:
	if words.is_empty():
		return
	var high := 30.0
	var wide := Draw.width(words, Tokens.size("small")) + 24.0
	var corner := Vector2(clampf(at.x - wide / 2.0, 0.0, maxf(size.x - wide, 0.0)),
		at.y - high if is_above else at.y)
	Draw.rounded(self, Rect2(corner, Vector2(wide, high)), Tokens.c("card_head"), 6, Tokens.c("line_strong"))
	Draw.text(self, corner + Vector2(12, 20), words, Tokens.size("small"), Tokens.c("text"))
