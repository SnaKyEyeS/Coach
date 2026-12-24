class_name ChosenRouteView
extends VBoxContainer
## The chosen world and route as a page shows it: its name, a line about it, the
## world's picture beside the map (or, for one of the rider's own routes, the
## map of the streets across), the figures and the profile. `route` is the
## content of the `chosen_route` area. A page may give its own line and figures;
## the profile is a control of its own (`RouteProfile`) and can stand alone.
## A flat road has none of this, and leads to the pickers.

signal world_wanted
signal route_wanted

## The least height of the picture and map, and of the profile: below, the page
## scrolls; above, they share the room there is.
const PANES := 170.0
const PROFILE := 130.0


## `under` replaces the route's own line, `figures` ([{name, text}]) its figures.
func _init(route: Dictionary, core: CoreProxy, under := "", figures: Array = []) -> void:
	add_theme_constant_override("separation", 12)
	var shown := CoreTypes.ShownRoute.new(route)
	var preview := shown.preview
	var words := under if under else shown.about_text
	if preview == null:
		add_child(_bare(shown, words))
		return
	add_child(UI.vbox(2, [UI.paragraph(shown.title, "H1", 1.2), UI.paragraph(words, "Muted")]))
	if shown.problem_text != null:
		add_child(_problem(str(shown.problem_text)))
	add_child(_panes(shown, core))
	add_child(_figures(figures if figures else route.preview.figures))
	var profile := RouteProfile.new(preview)
	profile.name = "Profile"
	profile.custom_minimum_size.y = PROFILE
	profile.size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_child(profile)


func _panes(shown: CoreTypes.ShownRoute, core: CoreProxy) -> Control:
	var row := UI.hbox(12)
	row.custom_minimum_size.y = PANES
	row.size_flags_vertical = Control.SIZE_EXPAND_FILL
	row.size_flags_stretch_ratio = 2.0
	var picture := RouteMap.picture_of(str(shown.picture_path)) if shown.picture_path != null else null
	if picture:
		var view := TextureRect.new()
		view.name = "Picture"
		view.texture = picture
		view.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
		view.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		view.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
		view.custom_minimum_size.x = 80
		row.add_child(UI.expand(view, 1.9))
	var line := RouteMap.of(shown.preview)
	var map: Control = line
	if shown.world_id == null and shown.preview.track != null:
		map = StreetMap.new(core, shown.route_id, line)
	map.name = "Map"
	map.custom_minimum_size.x = 80
	row.add_child(UI.expand(map))
	return row


func _figures(figures: Array) -> Control:
	var row := UI.flow(24)
	for figure: Dictionary in figures:
		row.add_child(UI.vbox(0, [UI.label(str(figure.text), "Title"), UI.label(str(figure.name), "TinyMuted")]))
	return row


## Where there is nothing to draw: the words, and the two ways to choose.
func _bare(shown: CoreTypes.ShownRoute, words: String) -> Control:
	var world := UI.button("Choose a world", "", func() -> void: world_wanted.emit(), 36)
	var route := UI.button("Choose a route", "", func() -> void: route_wanted.emit(), 36)
	world.set_meta("focus_key", "choose a world")
	route.set_meta("focus_key", "choose a route")
	var box := UI.vbox(12, [UI.paragraph(shown.title, "H1", 1.2), UI.paragraph(words, "Muted")])
	if shown.problem_text != null:
		box.add_child(_problem(str(shown.problem_text)))
	box.add_child(UI.flow(10, [world, route]))
	return UI.panel("CardRoomy", box)


func _problem(words: String) -> Control:
	var line := UI.paragraph(words, "", 1.4)
	line.add_theme_color_override("font_color", Tokens.c("warning"))
	return line
