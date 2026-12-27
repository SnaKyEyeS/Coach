class_name LargeMap
extends VBoxContainer
## The chosen road's map as large as the window has room for, to be put in a
## pop-up: its name, a way out, and the map. A world's map is as wide as its
## road asks; a map of the streets takes all the room and is asked for in that
## size; that one can be zoomed and dragged.

signal done

const HEAD := 40.0
const NARROWEST := 420.0

## The width the pop-up is to have.
var width := NARROWEST


## `route` is the content of the `chosen_route` area, `window` the window's size.
func _init(route: Dictionary, core: CoreProxy, window: Vector2, ends := RouteMap.Ends.UNMARKED) -> void:
	add_theme_constant_override("separation", 12)
	var shown := CoreTypes.ShownRoute.new(route)
	var close := UI.button("Close", "", func() -> void: done.emit(), 36)
	close.set_meta("focus_key", "close the map")
	close.ready.connect(close.grab_focus, CONNECT_DEFERRED)
	var title := UI.label(shown.title, "H2")
	title.clip_text = true
	UI.expand(title)
	# Room for the ring of the focused button, which the pop-up would cut.
	add_child(UI.margin(UI.hbox(16, [title, close]), 3, 3))
	var room := Vector2(minf(Picker.WIDTH, window.x * 0.94), window.y - 2.0 * Popover.EDGE) \
		- Vector2(Picker.FRAME, Picker.FRAME + HEAD + 18.0)
	var line := RouteMap.of(shown.preview)
	line.ends = ends
	var map: Control = line
	var wide := room
	if StreetMap.has_place(shown.world_id, shown.preview):
		map = StreetMap.new(core, shown.route_id, line, true)
		line.name = "Line"
	else:
		# The whole road at the room's height, or as high as its width allows.
		var asked := line.width_for(room.y)
		if asked > room.x:
			wide.y = floorf(room.y * room.x / asked)
		wide.x = minf(asked, room.x)
	map.name = "Map"
	map.custom_minimum_size = wide.floor()
	map.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	add_child(map)
	width = maxf(wide.x, NARROWEST) + Picker.FRAME
