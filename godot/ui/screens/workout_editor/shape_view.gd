class_name ShapeView
extends Control
## The shape of the workout that is edited, large, on a time axis: the core's
## blocks, brackets and marks. A press on a block chooses its step; its right
## edge is pulled to change how long it is, its top to change its target, a
## ramp's two ends each by its own corner. Where the pointer has been pulled to
## is told as a share of the axis or of the plot's height; what that stands for,
## snapped, and the words shown for it, are the core's.

## `change` is one of the draft's changes.
signal changed(change: Variant)

const HEIGHT := 154.0
const INSET := 12.0
## Room for the brackets above the plot and the axis below it.
const HEAD := 26.0
const FOOT := 20.0
## Room for the word "FTP" at the right.
const FTP_WIDE := 30.0
## How near an edge the pointer takes it.
const GRIP := 6.0
## A press that has not moved this far has not pulled anything.
const SLACK := 3.0

var _view: CoreTypes.EditorView
var _enabled := true
## The press that may become a pull: what it took, and where.
var _held: Dictionary = {}
var _pointer := Vector2.ZERO


func _init() -> void:
	custom_minimum_size = Vector2(200, HEIGHT)
	mouse_filter = Control.MOUSE_FILTER_STOP
	accessibility_name = "The shape of the workout"
	resized.connect(queue_redraw)


func show_view(view: CoreTypes.EditorView, enabled: bool) -> void:
	_view = view
	_enabled = enabled
	queue_redraw()


## Whether an edge is being pulled.
func is_pulling() -> bool:
	return not _held.is_empty() and _held.is_moved


## Lets go of the edge without keeping what it was pulled to.
func give_up() -> void:
	if is_pulling():
		changed.emit({"drag_end": {"keep": false}})
	_held = {}
	queue_redraw()


func plot() -> Rect2:
	return Rect2(INSET, HEAD, size.x - 2.0 * INSET - FTP_WIDE, size.y - HEAD - FOOT)


## Where a block is: left, right, and the two heights of its top.
func place_of(block: CoreTypes.ShapeBlock) -> Dictionary:
	var room := plot()
	var one := block.block
	return {"left": room.position.x + room.size.x * one.left, "right": room.position.x + room.size.x * one.right,
		"from": room.end.y - room.size.y * one.left_height, "to": room.end.y - room.size.y * one.right_height}


## What the pointer is on: {index, edge} with `edge` "" for the block itself;
## {} on nothing. An edge wins over the block behind it, a right edge over a top.
func hit(at: Vector2) -> Dictionary:
	if not _view:
		return {}
	var room := plot()
	var blocks := _view.shape.blocks
	var on_block := {}
	var on_top := {}
	for index in blocks.size():
		var block: CoreTypes.ShapeBlock = blocks[index]
		var box := place_of(block)
		if at.x < box.left - GRIP or at.x > box.right + GRIP:
			continue
		var along := clampf(inverse_lerp(box.left, box.right, at.x), 0.0, 1.0)
		var top: float = lerpf(box.from, box.to, along)
		if absf(at.x - box.right) <= GRIP and at.y >= minf(box.from, box.to) - GRIP and at.y <= room.end.y:
			return {"index": index, "edge": "length"}
		if at.x < box.left or at.x > box.right:
			continue
		if absf(at.y - top) <= GRIP and not block.block.is_free:
			var edge := "target"
			if block.is_ramp:
				edge = "from" if along < 0.3 else "to" if along > 0.7 else "target"
			on_top = {"index": index, "edge": edge}
		elif at.y > top and at.y <= room.end.y:
			on_block = {"index": index, "edge": ""}
	return on_top if not on_top.is_empty() else on_block


func _gui_input(event: InputEvent) -> void:
	if not _view or not _enabled:
		return
	var button := event as InputEventMouseButton
	if button and button.button_index == MOUSE_BUTTON_LEFT:
		if button.pressed:
			_press(button.position)
		else:
			_release()
		accept_event()
	var motion := event as InputEventMouseMotion
	if motion:
		_pointer = motion.position
		if _held.is_empty():
			_point(hit(motion.position))
		else:
			_pull(motion.position)


func _press(at: Vector2) -> void:
	var found := hit(at)
	if found.is_empty():
		return
	var block: CoreTypes.ShapeBlock = _view.shape.blocks[found.index]
	if found.edge == "":
		changed.emit({"choose": block.id})
		return
	var box := place_of(block)
	var top: float = box.from if found.edge == "from" else box.to if found.edge == "to" \
		else (box.from + box.to) / 2.0
	_held = {"index": found.index, "edge": found.edge, "pressed": at, "right": box.right, "top": top,
		"id": block.id, "is_moved": false}
	_point(found)


func _pull(at: Vector2) -> void:
	var by: Vector2 = at - _held.pressed
	if not _held.is_moved:
		if by.length() < SLACK:
			return
		_held.is_moved = true
		changed.emit({"drag_start": {"block": _held.index, "edge": _held.edge}})
	var room := plot()
	var to: float = (float(_held.right) + by.x - room.position.x) / room.size.x if _held.edge == "length" \
		else (room.end.y - float(_held.top) - by.y) / room.size.y
	changed.emit({"drag": to})
	queue_redraw()


func _release() -> void:
	if is_pulling():
		changed.emit({"drag_end": {"keep": true}})
	elif not _held.is_empty():
		changed.emit({"choose": _held.id})
	_held = {}
	queue_redraw()


func _point(found: Dictionary) -> void:
	var edge: String = found.get("edge", "none")
	mouse_default_cursor_shape = Control.CURSOR_HSIZE if edge == "length" \
		else Control.CURSOR_VSIZE if edge in ["target", "from", "to"] \
		else Control.CURSOR_POINTING_HAND if edge == "" else Control.CURSOR_ARROW


func _draw() -> void:
	if not _view:
		return
	var room := plot()
	var shape := _view.shape
	var small := Tokens.size("tiny")
	var line := Tokens.c("line_strong")
	var ftp_at := room.end.y - room.size.y * shape.ftp_height
	draw_dashed_line(Vector2(room.position.x, ftp_at), Vector2(room.end.x + 4, ftp_at), line, 1.0, 4.0)
	Draw.text(self, Vector2(room.end.x + 10, ftp_at + 4), "FTP", small, Tokens.c("muted"))
	var chosen_repeat := {}
	for bracket: CoreTypes.Bracket in shape.brackets:
		if bracket.is_chosen:
			chosen_repeat = bracket.raw
	if not chosen_repeat.is_empty():
		var left: float = room.position.x + room.size.x * float(chosen_repeat.left)
		var right: float = room.position.x + room.size.x * float(chosen_repeat.right)
		Draw.rounded(self, Rect2(left, room.position.y, right - left, room.size.y), Color(Tokens.c("accent"), 0.08), 4)
	var list := []
	for block: CoreTypes.ShapeBlock in shape.blocks:
		list.append(block.block.raw)
	Draw.blocks(self, room, list, 1.0, 2.0)
	for block: CoreTypes.ShapeBlock in shape.blocks:
		if block.is_chosen and chosen_repeat.is_empty():
			var box := place_of(block)
			var around := PackedVector2Array([Vector2(box.left, room.end.y), Vector2(box.left, box.from),
				Vector2(box.right - 1, box.to), Vector2(box.right - 1, room.end.y), Vector2(box.left, room.end.y)])
			draw_polyline(around, Color(Tokens.c("text"), 1.0 if block.is_first else 0.45), 2.0, true)
	draw_line(Vector2(room.position.x, room.end.y + 0.5), Vector2(room.end.x, room.end.y + 0.5), line, 1.0)
	_draw_brackets(room)
	_draw_axis(room)
	for mark: CoreTypes.Mark in shape.marks:
		var at := room.position.x + room.size.x * mark.place
		draw_line(Vector2(at, room.position.y), Vector2(at, room.end.y), Tokens.c("warning"), 2.0)
		Draw.text(self, Vector2(at + 5, room.position.y + 28), mark.text, small, Tokens.c("warning"))
	if not chosen_repeat.is_empty():
		var left: float = room.position.x + room.size.x * float(chosen_repeat.left)
		var right: float = room.position.x + room.size.x * float(chosen_repeat.right)
		Draw.rounded(self, Rect2(left, room.position.y, right - left, room.size.y), Color.TRANSPARENT, 4,
			Tokens.c("accent"), 2)
	_draw_pull(room)


func _draw_brackets(room: Rect2) -> void:
	var small := Tokens.size("tiny")
	for bracket: CoreTypes.Bracket in _view.shape.brackets:
		var left := room.position.x + room.size.x * bracket.left + 2.0
		var right := room.position.x + room.size.x * bracket.right - 2.0
		var y := 9.5 + 11.0 * bracket.depth
		var colour := Tokens.c("accent") if bracket.is_chosen else Tokens.c("line_strong")
		var middle := (left + right) / 2.0
		var half := Draw.width(bracket.text, small) / 2.0 + 6.0
		for side: Array in [[left, middle - half], [middle + half, right]]:
			if side[1] > side[0]:
				draw_line(Vector2(side[0], y), Vector2(side[1], y), colour, 1.0)
		draw_line(Vector2(left, y), Vector2(left, y + 6), colour, 1.0)
		draw_line(Vector2(right, y), Vector2(right, y + 6), colour, 1.0)
		Draw.text(self, Vector2(middle, y + 4), bracket.text, small, Tokens.c("text"), "regular",
			HORIZONTAL_ALIGNMENT_CENTER)


func _draw_axis(room: Rect2) -> void:
	var ticks := _view.shape.ticks
	for index in ticks.size():
		var tick: CoreTypes.Tick = ticks[index]
		var x := room.position.x + room.size.x * tick.place
		var align := HORIZONTAL_ALIGNMENT_LEFT if index == 0 \
			else HORIZONTAL_ALIGNMENT_RIGHT if index == ticks.size() - 1 else HORIZONTAL_ALIGNMENT_CENTER
		draw_line(Vector2(x, room.end.y), Vector2(x, room.end.y + 3), Tokens.c("line_strong"), 1.0)
		Draw.text(self, Vector2(x, room.end.y + 15), tick.text, Tokens.size("tiny"), Tokens.c("muted"), "regular",
			align)


## Where the edge was, and by the pointer what it stands for now.
func _draw_pull(room: Rect2) -> void:
	var drag := _view.drag
	if not is_pulling() or not drag:
		return
	var from: float = _held.right if _held.edge == "length" else _held.top
	if _held.edge == "length":
		draw_dashed_line(Vector2(from, room.position.y), Vector2(from, room.end.y), Tokens.c("text_soft"), 1.0, 3.0)
	else:
		draw_dashed_line(Vector2(room.position.x, from), Vector2(room.end.x, from), Tokens.c("text_soft"), 1.0, 3.0)
	var small := Tokens.size("small")
	var wide := Draw.width(drag.text, small) + 24.0
	var at := _pointer + Vector2(18, -4)
	if at.x + wide > size.x - INSET:
		at.x = _pointer.x - wide - 18
	at.y = clampf(at.y, 2.0, size.y - 34.0)
	Draw.rounded(self, Rect2(at, Vector2(wide, 30)), Tokens.c("card_head"), 6, Tokens.c("line_strong"))
	Draw.text(self, at + Vector2(12, 20), drag.text, small, Tokens.c("text"))
