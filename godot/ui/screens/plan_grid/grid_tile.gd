extends Button
## A session as a small tile: its workout's shape, its length and its name.
## Pressed, it offers what can be done with it; it is dragged to another day.

const HIGH := 48

## The session as the core has it in the grid.
var session: Dictionary


func _init(of: Dictionary) -> void:
	session = of
	name = "Session " + str(of.id)
	custom_minimum_size = Vector2(40, HIGH)
	# What it cannot take of a drag goes on to the day under it.
	mouse_filter = Control.MOUSE_FILTER_PASS
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	set_meta("focus_key", "session " + str(of.id))
	tooltip_text = str(of.title) if of.refused_text == null else "%s · %s" % [of.title, of.refused_text]
	accessibility_name = str(of.title)
	for state in ["normal", "hover", "pressed", "hover_pressed", "disabled", "focus"]:
		add_theme_stylebox_override(state, StyleBoxEmpty.new())
	for changed in [mouse_entered, mouse_exited, focus_entered, focus_exited]:
		changed.connect(queue_redraw)


func _get_drag_data(_at: Vector2) -> Variant:
	if session.refused_text != null:
		return null
	var held: Button = (get_script() as GDScript).new(session)
	held.custom_minimum_size.x = size.x
	held.size = size
	var carrier := Control.new()
	carrier.add_child(held)
	held.position = -size / 2.0
	set_drag_preview(carrier)
	return {"session": str(session.id)}


func _draw() -> void:
	var rect := Rect2(Vector2.ZERO, size)
	var is_plain: bool = session.blocks.is_empty() and not session.is_test
	var fill := Tokens.c("card_head" if session.is_ridden else "card_hover" if is_hovered() else "card")
	if is_plain:
		Draw.rounded(self, rect, fill, 6)
		Draw.dashed_box(self, rect, Tokens.c("dashed"), 6)
	else:
		Draw.rounded(self, rect, fill, 6, Tokens.c("line"))
	var small := Tokens.size("tiny")
	var ink := Tokens.c("text")
	var muted := Tokens.c("muted")
	var length := "" if session.length == null else str(session.length.text)
	var shape := Rect2(6, 7, maxf(size.x - 16.0 - Draw.width(length, small, "medium"), 16.0), 18)
	shape.size.x = minf(shape.size.x, 52.0)
	if is_plain:
		Draw.text(self, Vector2(6, 20), "no steps", 11, muted)
	else:
		Draw.blocks(self, shape, session.blocks, 1.0, 1.0)
	if length:
		Draw.text(self, Vector2(size.x - 6, 20), length, small, ink, "medium", HORIZONTAL_ALIGNMENT_RIGHT)
	var left := 5.0
	var title := str(session.title)
	if session.is_test:
		Draw.rounded(self, Rect2(left, 29, 28, 14), Tokens.c("accent"), 4)
		Draw.text(self, Vector2(left + 14, 40), "FTP", 10, Tokens.c("on_accent"), "medium",
			HORIZONTAL_ALIGNMENT_CENTER)
		left += 33.0
		title = title.trim_prefix("FTP ").capitalize()
	Draw.text(self, Vector2(left, 40), Draw.fit(title, 11, size.x - left - 3.0), 11, muted)
	if has_focus(true):
		draw_style_box(ThemeBuilder.focus_ring(6), rect)
