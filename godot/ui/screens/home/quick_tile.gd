extends PanelContainer
## A way into a ride with what was chosen last: a picture of it, its name and
## figures, the button that rides it and the way to another. Slim beside today's
## session, large where the ways into a ride lead.

## One of its two offers was pressed.
signal wanted(offer: CoreTypes.Offer)

const Parts := preload("res://ui/screens/home/home_parts.gd")
const PictureFile := preload("res://ui/components/picture_file.gd")

## The picture of a slim tile.
const SLIM := Vector2(112, 74)
## The map in the corner of a large tile's picture.
const INSET := 100.0

var _start: CoreTypes.QuickStart


## `picture_high` is the least height of a large tile's picture.
func _init(start: CoreTypes.QuickStart, large: bool, picture_high := 150.0) -> void:
	_start = start
	name = "Tile " + start.kind
	var advised := start.ride != null and start.ride.is_advised
	if large:
		theme_type_variation = "HomeTileLead" if advised else "HomeTileLarge"
		_large(picture_high)
	else:
		theme_type_variation = "HomeTile"
		_slim()


## A picture, the words and the buttons side by side. Where that would cut the
## name or the figures, the words have the width and the buttons go under them.
func _slim() -> void:
	var picture := _picture(SLIM.y)
	picture.custom_minimum_size = SLIM
	var title := Parts.line(_start.title, "Subtitle")
	var facts := Parts.line(_start.facts_text, "SmallMuted")
	var words := UI.vbox(1, [UI.caps(_start.label), title, facts])
	words.custom_minimum_size.x = 60
	var act := BoxContainer.new()
	act.vertical = true
	act.add_theme_constant_override("separation", 6)
	if _start.ride != null:
		var ride := _button(_start.ride, "ride")
		ride.custom_minimum_size.x = 78
		act.add_child(ride)
	var other := _other("Link" if _start.ride != null else "")
	other.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	act.add_child(other)
	var whole := BoxContainer.new()
	whole.add_theme_constant_override("separation", 12)
	for part: Control in [Parts.middle(picture), UI.expand(Parts.middle(words)), Parts.middle(act)]:
		whole.add_child(part)
	add_child(whole)
	var arrange := func() -> void:
		var needed := 0.0
		for line: Label in [title, facts]:
			needed = maxf(needed, line.get_theme_font("font").get_string_size(line.text,
				HORIZONTAL_ALIGNMENT_LEFT, -1, line.get_theme_font_size("font_size")).x)
		var margins := get_theme_stylebox("panel").get_minimum_size().x
		var beside := size.x >= margins + SLIM.x + needed + act.get_combined_minimum_size().x + 2 * 12.0
		# Never back and forth: only the width, which the row gives, decides.
		if picture.visible != beside:
			act.vertical = beside
			whole.vertical = not beside
			picture.visible = beside
	resized.connect(arrange)


func _large(picture_high: float) -> void:
	var head := Parts.middle(UI.caps(_start.label))
	var top := UI.hbox(8, [UI.expand(head)])
	if _start.ride != null:
		top.add_child(_other("Link"))
	var picture := _picture(picture_high)
	UI.expand_down(picture)
	var facts := UI.vbox(0, [Parts.line(_start.title, "Lead"), Parts.line(_start.facts_text, "Muted")])
	UI.expand(facts)
	var told := UI.hbox(10, [facts])
	if _start.note_text != null:
		told.add_child(Parts.bottom(UI.label(_start.note_text, "SmallMuted")))
	# With nothing to ride, the way to another is the tile's button.
	var button := _button(_start.ride, "ride", Tokens.TARGET_MAIN) if _start.ride != null \
		else _other("", Tokens.TARGET_MAIN)
	add_child(UI.vbox(8, [top, picture, told, button]))


func _button(offer: CoreTypes.Offer, deed: String, height := Tokens.TARGET) -> Button:
	return Parts.offer_button(offer, func(pressed: CoreTypes.Offer) -> void: wanted.emit(pressed),
		"%s %s" % [deed, _start.kind], height)


func _other(variation: String, height := 24) -> Button:
	var offer := _start.choose
	var button := UI.button(offer.label, variation, func() -> void: wanted.emit(offer), height)
	button.set_meta("focus_key", "choose " + _start.kind)
	return button


## The workout's shape, or the world's picture with its road in the corner, or
## the road alone.
func _picture(high: float) -> Control:
	if _start.kind == CoreTypes.QuickKind.WORKOUT:
		var frame := Parts.workout_frame(Parts.raw_blocks(_start.blocks), high, 8 if high < 100 else 12)
		frame.custom_minimum_size.x = 40
		return frame
	var texture := PictureFile.texture(_start.picture_path)
	var map: RouteMap = null
	if _start.preview != null:
		map = RouteMap.of(_start.preview)
	elif texture == null:
		map = RouteMap.new(RouteMap.SHAPE, true)
	if texture == null:
		return _framed(map, high)
	var view := MapPanes.picture(texture)
	view.custom_minimum_size = Vector2(40, high)
	view.clip_contents = true
	if map != null and theme_type_variation != "HomeTile" and high >= INSET + 16.0:
		var inset := _framed(map, INSET)
		inset.set_anchors_preset(Control.PRESET_BOTTOM_RIGHT)
		inset.offset_left = -INSET - 8
		inset.offset_top = -INSET - 8
		inset.offset_right = -8
		inset.offset_bottom = -8
		view.add_child(inset)
	elif map != null:
		map.free()
	return view


func _framed(map: RouteMap, high: float) -> PanelContainer:
	# So small, it is the road's shape alone.
	if high <= INSET:
		map.landmarks = [] as Array[CoreTypes.Landmark]
		map.metres_per_unit = 0.0
	var frame := PanelContainer.new()
	frame.add_theme_stylebox_override("panel", ThemeBuilder.box(Tokens.c("bg"), Tokens.c("line"), 6))
	map.custom_minimum_size = Vector2(40, high)
	frame.add_child(map)
	return frame
