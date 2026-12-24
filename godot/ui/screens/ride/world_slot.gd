class_name WorldSlot
extends Control
## The place behind the numbers where the 3D world goes. This is a placeholder:
## a world scene replaces it, named by the project setting `coach/world_scene`.
##
## The interface of a world scene, whose root is a `Control` filling the screen:
##   func setup(ride_setup: Dictionary)  once, before the first snapshot: the
##       content of the `ride_setup` area's `ride` (title, world, course, ftp_w…).
##   func apply(live: Dictionary)  for every snapshot of the `live_ride` area's
##       `ride`: speed_kmh, distance_m, gradient_percent, course_position,
##       altitude_m, cadence_rpm, power_w, progress. A value may be null. The
##       scene moves smoothly between snapshots and computes no ride figures.
## It takes no input: the numbers lie on top of it.


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	resized.connect(queue_redraw)


func setup(_ride_setup: Dictionary) -> void:
	pass


func apply(_live: Dictionary) -> void:
	pass


func _draw() -> void:
	var stops := [[0.0, "world_top"], [0.45, "world_mid"], [0.55, "world_low"], [1.0, "world_low"]]
	for i in stops.size() - 1:
		var y0: float = size.y * stops[i][0]
		var y1: float = size.y * stops[i + 1][0]
		var a := Tokens.c(stops[i][1]).darkened(0.25 if Tokens.dark else 0.0)
		var b := Tokens.c(stops[i + 1][1]).darkened(0.25 if Tokens.dark else 0.0)
		draw_polygon(PackedVector2Array([Vector2(0, y0), Vector2(size.x, y0), Vector2(size.x, y1), Vector2(0, y1)]),
			PackedColorArray([a, a, b, b]))
	Draw.text(self, size / 2.0, "WORLD VIEW", 22, Tokens.c("text"), "regular", HORIZONTAL_ALIGNMENT_CENTER, 2)
