class_name ProfileView
extends Control
## The bar profile of a workout (the core's blocks). `position` of 0 or more
## marks where the ride is and fades what is behind it.

var blocks: Array = []
var gap := 2.0
var radius := 2.0
var position_now := -1.0


func _init(list: Array, height: float, gap_px := 2.0, radius_px := 2.0, description := "") -> void:
	blocks = list
	gap = gap_px
	radius = radius_px
	custom_minimum_size = Vector2(40, height)
	tooltip_text = description
	mouse_filter = Control.MOUSE_FILTER_PASS if description else Control.MOUSE_FILTER_IGNORE
	resized.connect(queue_redraw)


func _draw() -> void:
	Draw.blocks(self, Rect2(Vector2.ZERO, size), blocks, gap, radius, position_now)
