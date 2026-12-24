class_name RoadPicker
extends VBoxContainer
## Where to ride: a world and a route of it, in two drop-down lists. It is given
## plain values and knows nothing of the core:
## `worlds` is `[{id, name, routes: [{id, name, length_m, climb_m}]}]`, in the
## order of the list. A world with one route shows it in a line instead of a
## list. A route's `length_m` and `climb_m` may be null.

signal chosen(world_id: String, route_id: String)


func _init(worlds: Array, world_id: String, route_id: String) -> void:
	add_theme_constant_override("separation", 10)
	var at := 0
	for i in worlds.size():
		if str(worlds[i].id) == world_id:
			at = i
	var world_list := _list("World", worlds, at)
	world_list.item_selected.connect(func(index: int) -> void:
		var routes: Array = worlds[index].routes
		chosen.emit(str(worlds[index].id), str(routes[0].id)))
	add_child(_row("World", world_list))

	var routes: Array = worlds[at].routes
	if routes.size() == 1 and str(worlds[at].id) != "":
		add_child(_row("Route", null))
		var line := UI.paragraph(_line(routes[0]), "SmallMuted", 1.4)
		add_child(line)
		return
	var current := 0
	for i in routes.size():
		if str(routes[i].id) == route_id:
			current = i
	var route_list := _list("Route", routes, current)
	route_list.item_selected.connect(func(index: int) -> void:
		chosen.emit(str(worlds[at].id), str(routes[index].id)))
	add_child(_row("Route", route_list))
	if routes[current].get("length_m") != null:
		add_child(UI.paragraph(_line(routes[current], false), "SmallMuted", 1.4))


func _list(name_of: String, entries: Array, current: int) -> OptionButton:
	var list := OptionButton.new()
	list.theme_type_variation = "Field"
	list.fit_to_longest_item = false
	list.clip_text = true
	list.custom_minimum_size = Vector2(200, Tokens.TARGET)
	list.tooltip_text = name_of
	list.set_meta("focus_key", name_of.to_lower())
	for entry: Dictionary in entries:
		list.add_item(str(entry.name))
	list.select(current)
	return list


func _row(name_of: String, control: Control) -> Control:
	var label := UI.label(name_of)
	UI.expand(label)
	label.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.flow(12, [label, control])


func _line(route: Dictionary, with_name := true) -> String:
	var parts := PackedStringArray()
	if with_name:
		parts.append(str(route.name))
	if route.get("length_m") != null:
		parts.append(Format.km(route.length_m))
	if route.get("climb_m") != null:
		parts.append(Format.whole(route.climb_m, "m") + " of climbing")
	return " · ".join(parts)
