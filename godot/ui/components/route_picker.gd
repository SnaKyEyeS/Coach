class_name RoutePicker
extends Picker
## Which route to ride in the chosen world, or without one: the routes on the
## left, the selected one on the right. Without a world the rider's own are
## among them; he imports GPX files at the foot of the list and removes one
## with the core's offer, which asks first. One of them that has a place is shown
## over the streets, for which the picker holds the core's map while it is up.

const LIST := 330.0
const NARROW_LIST := 250.0
## The least height of a map of the streets: less shows too little of them.
const STREETS := 170.0

## Which removal is being asked about (see `OfferBar`).
var _asking := {}
var _preview: VBoxContainer
var _remove: MarginContainer
## The routes there were, so that an imported one is selected when it comes.
var _known: Array = []
var file_dialog: FileDialog
## What has turned up in the watched folder.
var found: FoundRoutes
var _imports := ImportRun.new()


func _init(in_shell: Shell) -> void:
	super(in_shell, "Choose a route", "Use this route")
	found = FoundRoutes.new(core)
	# Its room is kept, so that nothing moves when it comes or goes.
	head.custom_minimum_size.y = 30
	head.add_child(found)
	head.move_child(found, 1)


func _enter_tree() -> void:
	StreetMap.hold(core)


## However it was closed: the page's map is asked for again, and where the page
## has none the core's is put away.
func _exit_tree() -> void:
	StreetMap.hand_back(core, get_tree())
	if get_tree().get_nodes_in_group(StreetMap.GROUP).is_empty():
		StreetMap.close(core)


## The world whose routes these are: the chosen one.
func world() -> CoreTypes.WorldChoice:
	var all := worlds()
	for one in all:
		if one.is_chosen:
			return one
	return null if all.is_empty() else all[0]


func route() -> CoreTypes.RouteChoice:
	var here := world()
	if here != null:
		for one in here.routes:
			if one.id == selected:
				return one
	return null


func compose(_place: Variant) -> void:
	var here := world()
	var none := here.id == null
	_title.text = "Choose a route"
	# What is taken in from the folder is a route without a world.
	found.wanted = none
	_about.text = "%s · %s" % [here.name if not none else "Without a world", _about.text] if _about.text \
		else (here.name if not none else "Without a world")
	var rows := UI.vbox(6)
	var chosen := ""
	var ids: Array = []
	for one in here.routes:
		ids.append(one.id)
		var row := _row(one)
		choice(one.id, row)
		rows.add_child(row)
		if one.is_chosen:
			chosen = one.id
	# One that has just been imported is the one meant.
	var new_ones := ids.filter(func(id: String) -> bool: return not _known.has(id))
	if not _known.is_empty() and new_ones.size() == 1:
		selected = new_ones[0]
	elif not _choices.has(selected):
		selected = chosen if chosen else str(ids[0])
	_known = ids
	# Room for the ring of the focused row, which the list would cut.
	var list := UI.scroll(UI.margin(rows, 3, 3))
	list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var left := UI.vbox(8, [list])
	if none:
		var bring := UI.button("Import GPX files…", "", ask_for_file)
		bring.disabled = not shell.is_ready_for_commands()
		left.add_child(bring)
	else:
		left.add_child(UI.paragraph("More routes to come.", "SmallMuted"))
	left.custom_minimum_size.x = LIST if none else NARROW_LIST
	_preview = UI.vbox(8)
	UI.expand(_preview)
	var both := UI.hbox(16, [left, _preview])
	both.custom_minimum_size.y = clampf(get_viewport_rect().size.y - 190.0, 300.0, 520.0)
	body.add_child(both)
	_show_route()


func _row(one: CoreTypes.RouteChoice) -> Button:
	var title := UI.label(one.name, "Lead")
	title.clip_text = true
	title.add_theme_font_size_override("font_size", Tokens.size("body"))
	var facts := "" if one.preview == null else one.preview.facts_text
	var from := UI.label(one.source_text, "TinyMuted")
	var column := UI.vbox(1, [title, UI.hbox(8, [UI.label(facts, "SmallMuted"), UI.spacer(), from])])
	var inside := UI.margin(column, 12, 6)
	inside.set_anchors_preset(Control.PRESET_FULL_RECT)
	WorldPicker._let_through(inside)
	var row := Button.new()
	row.custom_minimum_size.y = 52
	row.add_child(inside)
	return row


func _show_route() -> void:
	UI.clear(_preview)
	var one := route()
	if one == null:
		return
	var seen := one.preview
	if seen == null:
		var words := UI.paragraph(str(one.about_text) if one.about_text != null else "No preview.",
			"Muted")
		words.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		words.size_flags_vertical = Control.SIZE_EXPAND | Control.SIZE_SHRINK_CENTER
		_preview.add_child(words)
		return
	var map := RouteMap.of(seen)
	var profile := RouteProfile.new(seen)
	profile.named.connect(map.name_first)
	var figures: Array = []
	for figure in seen.figures:
		figures.append(UI.vbox(0, [UI.label(figure.text, "Title"), UI.label(figure.name, "TinyMuted")]))
	# A world's map is as wide as its road asks, its picture in the rest.
	var picture: ImageTexture = null
	if seen.backdrop != null and world().picture_path != null:
		picture = RouteMap.picture_of(str(world().picture_path))
	var top: Control = map
	if StreetMap.has_place(world().id, seen):
		map.name = "Line"
		top = StreetMap.new(core, one.id, map, true, StreetMap.RESTED)
		top.name = "Map"
		top.custom_minimum_size.y = STREETS
	elif picture != null:
		top = MapPanes.new(map, MapPanes.picture(picture))
	top.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_preview.add_child(top)
	_preview.add_child(profile)
	var row := UI.hbox(12)
	for figure: Control in figures:
		row.add_child(UI.expand(figure))
	_preview.add_child(row)
	if one.reach != null:
		_preview.add_child(UI.paragraph(one.reach.text, ""))
	if one.about_text != null:
		_preview.add_child(UI.paragraph(str(one.about_text), "SmallMuted"))


func compose_footer() -> void:
	_remove = MarginContainer.new()
	UI.expand(_remove)
	_remove.size_flags_stretch_ratio = 6.0
	footer.add_child(_remove)
	_offer_removal()


func _offer_removal() -> void:
	UI.clear(_remove)
	var one := route()
	if one == null or one.remove == null:
		return
	var offers: Array[CoreTypes.Offer] = [one.remove]
	_remove.add_child(OfferBar.new(offers, core, one.id, _asking, shell.is_ready_for_commands()).in_a_line())


func selection_changed() -> void:
	_asking.clear()
	_show_route()
	_offer_removal()


func offer() -> CoreTypes.Offer:
	var one := route()
	return null if one == null else one.choose


func steps(key: Key) -> int:
	match key:
		KEY_UP:
			return -1
		KEY_DOWN:
			return 1
	return 0


## The computer's own file dialog, for GPX files.
func ask_for_file() -> void:
	if file_dialog == null:
		file_dialog = UI.files_dialog("Import GPX files",
			PackedStringArray(["*.gpx, *.GPX ; GPX routes"]), import_files)
		add_child(file_dialog)
	file_dialog.popup_centered(Vector2i(800, 560))


## Each file is one command of the core's; a refused one is said in a notice with
## its name, and the last route to come in is the one selected.
func import_files(paths: PackedStringArray) -> void:
	_imports.says_every_refusal = true
	_imports.start(core, paths)


## Escape closes the list of what was found before it closes the dialog.
func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if found.is_open() and key and key.pressed:
		if key.keycode == KEY_ESCAPE:
			get_viewport().set_input_as_handled()
			found.close()
		return
	super(event)
