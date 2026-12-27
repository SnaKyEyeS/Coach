class_name ChosenRouteView
extends VBoxContainer
## The chosen world and route as a page shows it: its name, a line about it, the
## world's picture beside the map (or, for one of the rider's own routes, the
## map of the streets across), the figures and the profile. A flat road has a
## drawing for its picture, and leads to the pickers. `route` is the
## content of the `chosen_route` area. A page may give its own line and figures;
## the profile is a control of its own (`RouteProfile`) and can stand alone.
## For a race (`race`) the profile runs over all its laps with the marks, the map
## says where it starts and finishes, and a flat road has figures and a level
## line too. A race on a road that cannot be read has no profile.

signal world_wanted
signal route_wanted
## The map was pressed: it is to be shown large (`LargeMap`).
signal map_wanted

## The least height of the picture and map, and of the profile: below, the page
## scrolls; above, they share the room there is.
const PANES := 170.0
const PROFILE := 130.0


## `under` replaces the route's own line, `figures` ([{name, text}]) its figures;
## `kind` says above the title what sort of ride the page is of.
func _init(route: Dictionary, core: CoreProxy, under := "", figures: Array = [], kind := "",
		race: CoreTypes.RaceSetup = null) -> void:
	add_theme_constant_override("separation", 12)
	var shown := CoreTypes.ShownRoute.new(route)
	var preview := shown.preview
	var words := under if under else shown.about_text
	if preview == null:
		_bare(shown, words, kind, figures, race)
		return
	add_child(_head(shown, words, kind))
	# A race's page is told what is wrong with a road where Start is.
	if shown.problem_text != null and race == null:
		add_child(_problem(str(shown.problem_text)))
	var panes := _panes(shown, core, race)
	add_child(panes)
	# A race's figures are its own, and there are none if it cannot read the road.
	add_child(_figures(figures if figures or race != null else route.preview.figures))
	if race != null and race.length_m == null:
		return
	var profile := _profile(preview, race)
	var map := panes.find_child("Map", true, false) as RouteMap
	if map:
		profile.named.connect(map.name_first)
	add_child(profile)


## How a race's map is marked.
static func ends_of(race: CoreTypes.RaceSetup) -> RouteMap.Ends:
	return RouteMap.Ends.LOOP if race.is_loop else RouteMap.Ends.ONE_WAY


func _profile(preview: CoreTypes.RoutePreview, race: CoreTypes.RaceSetup) -> RouteProfile:
	var profile := RouteProfile.new(preview)
	if race != null:
		var from: float = race.roll_out.start_m if race.roll_out.start_m != null else 0.0
		profile.over_a_race(race.laps.value, race.length_m, race.marks, str(race.start_text), str(race.end_text),
			false, from)
	profile.name = "Profile"
	profile.custom_minimum_size.y = PROFILE
	profile.size_flags_vertical = Control.SIZE_EXPAND_FILL
	return profile


func _head(shown: CoreTypes.ShownRoute, words: String, kind: String) -> Control:
	var head := UI.vbox(2, [UI.paragraph(shown.title, "H1", 1.2), UI.paragraph(words, "Muted")])
	if kind:
		var label := UI.caps(kind)
		label.name = "Kind"
		head.add_child(label)
		head.move_child(label, 0)
	return head


func _panes(shown: CoreTypes.ShownRoute, core: CoreProxy, race: CoreTypes.RaceSetup) -> Control:
	var line := RouteMap.of(shown.preview)
	if race != null:
		line.ends = ends_of(race)
	line.name = "Map"
	line.custom_minimum_size.x = 80
	var row: Control = line
	var picture := RouteMap.picture_of(str(shown.picture_path)) if shown.picture_path != null else null
	if StreetMap.has_place(shown.world_id, shown.preview):
		row = StreetMap.new(core, shown.route_id, line)
		line.name = "Line"
		row.name = "Map"
	elif picture:
		row = MapPanes.new(line, MapPanes.picture(picture))
	var cover := _cover()
	if row is StreetMap:
		(row as StreetMap).openable(cover)
	else:
		(line if row is MapPanes else row).add_child(cover)
	row.custom_minimum_size.y = PANES
	row.size_flags_vertical = Control.SIZE_EXPAND_FILL
	row.size_flags_stretch_ratio = 2.0
	return row


## A button that lies over a map and opens it large.
func _cover() -> Button:
	var cover := UI.button("", "Cover", func() -> void: map_wanted.emit(), 0)
	cover.name = "Open map"
	cover.set_meta("focus_key", "map")
	cover.tooltip_text = "Open the map large"
	cover.mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	cover.set_anchors_preset(Control.PRESET_FULL_RECT)
	return cover


func _figures(figures: Array) -> Control:
	var row := UI.flow(24)
	for figure: Dictionary in figures:
		row.add_child(UI.vbox(0, [UI.label(str(figure.text), "Title"), UI.label(str(figure.name), "TinyMuted")]))
	return row


## Where the core has no road to draw, as on the flat one: the drawing of the
## world picker's "No world" for a picture, and the two ways to choose. No
## figure and no map is made up.
func _bare(shown: CoreTypes.ShownRoute, words: String, kind: String, figures: Array,
		race: CoreTypes.RaceSetup) -> void:
	add_child(_head(shown, words, kind))
	if shown.problem_text != null and race == null:
		add_child(_problem(str(shown.problem_text)))
	var drawing := RouteMap.new(RouteMap.SHAPE, true)
	drawing.name = "Drawing"
	drawing.custom_minimum_size.y = PANES
	drawing.size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_child(drawing)
	if race != null:
		add_child(_figures(figures))
	if race != null and race.length_m != null:
		# A level line needs no more than its least: the drawing has the room.
		var level := _profile(null, race)
		level.size_flags_vertical = Control.SIZE_FILL
		add_child(level)
	var world := UI.button("Choose a world", "", func() -> void: world_wanted.emit(), 36)
	var route := UI.button("Choose a route", "", func() -> void: route_wanted.emit(), 36)
	world.set_meta("focus_key", "choose a world")
	route.set_meta("focus_key", "choose a route")
	add_child(UI.flow(10, [world, route]))


func _problem(words: String) -> Control:
	var line := UI.paragraph(words, "", 1.4)
	line.add_theme_color_override("font_color", Tokens.c("warning"))
	return line
