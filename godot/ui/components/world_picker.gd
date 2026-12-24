class_name WorldPicker
extends Picker
## Which world to ride in: a grid of pictures, each with its name and a line.
## "No world" comes first. The route through it is chosen in the other picker;
## choosing a world keeps the route if it is one of its own, else takes its first.

const CARD := 210.0
const GAP := 12.0

var columns := 1


func _init(in_shell: Shell) -> void:
	super(in_shell, "Choose a world", "Use this world")


## A world by the name the grid knows it by; "" is no world.
static func name_of(id: Variant) -> String:
	return "none" if id == null else "world " + str(id)


func compose(_place: Variant) -> void:
	var all := worlds()
	columns = clampi(int((room() + GAP) / (CARD + GAP)), 2, maxi(all.size(), 2))
	var wide := floorf((room() - GAP * (columns - 1)) / columns)
	var grid := GridContainer.new()
	grid.columns = columns
	grid.add_theme_constant_override("h_separation", int(GAP))
	grid.add_theme_constant_override("v_separation", int(GAP))
	var chosen := ""
	for world in all:
		var key := name_of(world.id)
		var card := _card(world, wide)
		choice(key, card)
		grid.add_child(card)
		if world.is_chosen:
			chosen = key
	if not _choices.has(selected):
		selected = chosen if chosen else name_of(all[0].id)
	# Room for the ring of the focused card.
	body.add_child(UI.margin(grid, 2, 2))


func _card(world: CoreTypes.WorldChoice, wide: float) -> Button:
	var still := roundf((wide - 4.0) * 0.52)
	var picture := _picture(world)
	picture.custom_minimum_size = Vector2(wide - 4.0, still)
	var title := UI.label(world.name, "Lead")
	title.clip_text = true
	var about := UI.paragraph(world.about_text, "TinyMuted", 1.3)
	about.max_lines_visible = 2
	var words := UI.margin(UI.vbox(2, [title, about]), 9, 6)
	var column := UI.vbox(0, [picture, words])
	column.set_anchors_preset(Control.PRESET_FULL_RECT)
	column.offset_left = 2
	column.offset_top = 2
	column.offset_right = -2
	_let_through(column)
	var card := Button.new()
	card.custom_minimum_size = Vector2(wide, still + 72.0)
	card.clip_contents = true
	card.add_child(column)
	return card


## Its picture if it names one that can be read; else, and for no world, a road
## among contour lines.
func _picture(world: CoreTypes.WorldChoice) -> Control:
	var image := _read(world.picture_path)
	if image == null:
		return RouteMap.new(RouteMap.SHAPE, true)
	var view := TextureRect.new()
	view.texture = ImageTexture.create_from_image(image)
	view.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	view.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	return view


## Read from its bytes: a world's files are not part of the project and are
## never imported.
static func _read(path: Variant) -> Image:
	if path == null or not FileAccess.file_exists(str(path)):
		return null
	var bytes := FileAccess.get_file_as_bytes(str(path))
	var image := Image.new()
	var read := ERR_FILE_UNRECOGNIZED
	match str(path).get_extension().to_lower():
		"webp":
			read = image.load_webp_from_buffer(bytes)
		"jpg", "jpeg":
			read = image.load_jpg_from_buffer(bytes)
		"png":
			read = image.load_png_from_buffer(bytes)
	return image if read == OK else null


static func _let_through(node: Node) -> void:
	if node is Control:
		(node as Control).mouse_filter = Control.MOUSE_FILTER_IGNORE
	for child in node.get_children():
		_let_through(child)


## The route taken with the selected world.
func offer() -> CoreTypes.Offer:
	for world in worlds():
		if name_of(world.id) == selected:
			for route in world.routes:
				if route.is_chosen:
					return route.choose
			return world.routes[0].choose
	return null


func steps(key: Key) -> int:
	match key:
		KEY_LEFT:
			return -1
		KEY_RIGHT:
			return 1
		KEY_UP:
			return -columns
		KEY_DOWN:
			return columns
	return 0
