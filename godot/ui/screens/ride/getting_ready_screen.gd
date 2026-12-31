extends Screen
## Between "Start" and the ride: the loading screen. The world is built, and only
## then is the core asked to start, so that the clock, the recording and a race's
## countdown begin in a world that is there. Going back starts nothing, and is no
## longer to be had once the start is asked: the ride then comes, and is ended as any
## other. A world that cannot be built does not hold the ride up: its place says so.

const PictureFile := preload("res://ui/components/picture_file.gd")
## The picture is drawn no larger than it stays sharp, and smaller where the
## window is low, leaving room for what stands under it.
const PICTURE_HIGHEST := 405.0
const PICTURE_LOWEST := 90.0
const BELOW_PICTURE := 290.0
const BAR_HIGH := 6.0

var _asked := false
var _way_back: Button
## The line under the bar, which says "Starting…" while the answer is awaited.
var _line: Label
## The world being built, its bar and its per cent: the bar is filled in place,
## and nothing else is made anew for it.
var _world: WorldSlot
var _bar: ProgressBar
var _share: Label


func page_width() -> String:
	return "fill"


func watched() -> Array[String]:
	return ["preparation", "worlds"]


## By the window, which nothing on the page can change: by the page's own size,
## a page that asks for more than the window would be made anew without end.
func layout_key() -> String:
	return str(Vector2i(get_viewport_rect().size))


func compose() -> Control:
	# Only `Shell.start_ride` comes here, with the world to build.
	if not args.has("world"):
		return Control.new()
	_world = shell.world_for(str(args.world), str(args.name),
		Format.text(core.object("worlds"), "quality"))
	if args.get("race", false):
		_world.expect_riders()
	if not _world.settled.is_connected(_start):
		_world.settled.connect(_start)
		_world.progressed.connect(_fill)
	if _world.is_settled():
		_start.call_deferred()
	# Over the whole window: what is behind is still being made.
	var ground := PanelContainer.new()
	ground.name = "Loading"
	ground.add_theme_stylebox_override("panel", ThemeBuilder.box(Tokens.c("bg"), Color.TRANSPARENT, 0))
	var middle := CenterContainer.new()
	middle.add_child(_card())
	ground.add_child(middle)
	_fill()
	return ground


func _card() -> Control:
	var preparation := core.object("preparation")
	var window := get_viewport_rect().size
	var high := clampf(minf(window.y - BELOW_PICTURE, (window.x - 2.0 * Tokens.PAGE_SIDE) * 9.0 / 16.0),
		PICTURE_LOWEST, PICTURE_HIGHEST)
	var wide := roundf(high * 16.0 / 9.0)
	var parts: Array = []
	var texture := PictureFile.texture(_picture_path())
	if texture != null:
		var view := MapPanes.picture(texture)
		view.custom_minimum_size = Vector2(wide, high)
		view.clip_contents = true
		parts.append(UI.margin(view, 0, 0, 0, 12))
	var ride: Variant = preparation.get("ride")
	if ride:
		parts.append(_centred(UI.caps(str(ride.title)), "RideName"))
	parts.append(_centred(UI.label(str(args.name), "H1"), "World"))
	var place: Variant = preparation.get("chosen_place")
	if place is Dictionary and place.route_name != str(args.name):
		parts.append(_centred(UI.label(str(place.route_name), "Muted"), "Route"))
	parts.append(UI.margin(_progress(), 0, 12, 0, 0))
	parts.append(_centred(UI.label(Format.text(preparation, "loading_text"), ""), "Doing"))
	_line = UI.label(Format.text(preparation, "starting_text" if _asked else "set_off_text"), "Muted")
	parts.append(_centred(_line, "SetOff"))
	_way_back = UI.button("Back", "", escape)
	_way_back.name = "Back"
	_way_back.disabled = _asked
	_way_back.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	parts.append(UI.margin(_way_back, 0, 16, 0, 0))
	var card := UI.vbox(8, parts)
	card.custom_minimum_size.x = maxf(wide, 420.0)
	return card


## A slim bar and its per cent, in a room of its own that no figure changes.
func _progress() -> Control:
	_bar = ProgressBar.new()
	_bar.name = "Progress"
	_bar.show_percentage = false
	_bar.max_value = 1.0
	_bar.step = 0.0
	_bar.custom_minimum_size.y = BAR_HIGH
	_bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_bar.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_bar.add_theme_stylebox_override("background", ThemeBuilder.box(Tokens.c("line"), Color.TRANSPARENT, 3))
	_bar.add_theme_stylebox_override("fill", ThemeBuilder.box(Tokens.c("accent"), Color.TRANSPARENT, 3))
	_share = UI.label("", "SmallMuted")
	_share.name = "Share"
	_share.custom_minimum_size.x = 44
	_share.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	return UI.hbox(8, [_bar, _share])


func _fill() -> void:
	if is_instance_valid(_bar):
		_bar.value = _world.share
		_share.text = "%d %%" % int(_world.share * 100.0)


func _picture_path() -> Variant:
	for world: Dictionary in core.object("worlds").get("worlds", []):
		if str(world.id) == str(args.world):
			return world.get("picture")
	return null


static func _centred(label: Label, name_of: String) -> Label:
	label.name = name_of
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	# A short line: one that wraps would ask for a height of its own, in a box
	# whose width is not yet known.
	label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	label.custom_minimum_size.x = 20
	return label


func escape() -> void:
	if not _asked:
		shell.go("start")


func _start() -> void:
	if _asked or shell.screen != self:
		return
	_asked = true
	if is_instance_valid(_way_back):
		_way_back.disabled = true
	if is_instance_valid(_line):
		_line.text = Format.text(core.object("preparation"), "starting_text")
	var result: Dictionary = await core.act("start_ride")
	# The page before the ride says why it did not start.
	if not result.get("ok", false) and is_inside_tree():
		shell.go("start")
