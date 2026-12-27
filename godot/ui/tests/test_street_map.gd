extends TestCase
## The map of the streets, zoomed and dragged: the picture moves at once, the
## core is asked only once it rests, the line stays on its streets in the new
## picture, and the whole route is a button away. Nothing here depends on how
## fast the machine draws: it waits for what is to happen.

const ROUTE := "gpx-paterberg"


## The page before a free ride on an imported route.
func _page(window := Vector2i(1440, 900)) -> Stage:
	var stage := await open(window)
	stage.fixture._choose("free")
	stage.shell.go("start")
	await stage.frames(4)
	stage.fixture._choose_route(null, ROUTE)
	await _until(_is_up.bind(stage, false), "the page's map")
	stage.fixture.sent.clear()
	return stage


## The same with the map opened large.
func _large() -> Stage:
	var stage := await _page()
	(stage.shell.screen.find_child("Open map", true, false) as Button).pressed.emit()
	await _until(_is_up.bind(stage, true), "the large map")
	await stage.frames(4)
	await _until(func() -> bool: return not _asked(stage).is_empty(), "asked for the large one")
	await stage.frames(4)
	stage.fixture.sent.clear()
	return stage


## Whether the page's map, or the large one, shows its picture.
func _is_up(stage: Stage, large: bool) -> bool:
	var under: Node = stage.shell.popover if large else stage.shell.screen
	return under != null and _map(under) != null and _shown(_map(under)) != null


func _map(under: Node) -> StreetMap:
	return under.find_child("Map", true, false) as StreetMap


func _sheet(map: StreetMap) -> StreetMap.Sheet:
	return map.get("_sheet") as StreetMap.Sheet


func _shown(map: StreetMap) -> CoreTypes.MappedRoute:
	return _sheet(map).map if _sheet(map).visible else null


func _button(map: StreetMap) -> Button:
	return map.get_node("Whole route") as Button


func _asked(stage: Stage) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("open_route_map")) \
		.map(func(c: Dictionary) -> Dictionary: return c.open_route_map)


func _until(holds: Callable, what: String) -> void:
	var end := Time.get_ticks_msec() + 20000
	while not holds.call():
		if Time.get_ticks_msec() > end:
			check(false, "it does not come to that: " + what)
			return
		await get_tree().process_frame


## Waits out a rest, so that what would be asked has been.
func _rest() -> void:
	await get_tree().create_timer(StreetMap.MOVE_RESTED + 0.2).timeout
	await get_tree().process_frame


## Waits for the picture of the view that was asked for.
func _arrived(map: StreetMap) -> void:
	await _until(func() -> bool: return _sheet(map).is_still() and _shown(map) != null, "the new picture")


func _mouse(stage: Stage, button: MouseButton, at: Vector2, pressed: bool) -> void:
	var event := InputEventMouseButton.new()
	event.button_index = button
	event.position = at
	event.global_position = at
	event.pressed = pressed
	stage.push_input(event, true)


func _motion(stage: Stage, at: Vector2) -> void:
	var event := InputEventMouseMotion.new()
	event.position = at
	event.global_position = at
	event.button_mask = MOUSE_BUTTON_MASK_LEFT
	stage.push_input(event, true)


func _wheel(stage: Stage, at: Vector2, notches: int) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	for i in absi(notches):
		for pressed in [true, false]:
			_mouse(stage, MOUSE_BUTTON_WHEEL_UP if notches > 0 else MOUSE_BUTTON_WHEEL_DOWN, at, pressed)


## A drag by `by`, held at its end unless it is let go.
func _drag(stage: Stage, from: Vector2, by: Vector2, let_go := true) -> void:
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	_mouse(stage, MOUSE_BUTTON_LEFT, from, true)
	_motion(stage, from + by / 2.0)
	_motion(stage, from + by)
	if let_go:
		_mouse(stage, MOUSE_BUTTON_LEFT, from + by, false)


## Where the line's first point and the first named place are drawn.
func _marks(map: StreetMap) -> Array[Vector2]:
	var sheet := _sheet(map)
	var place := sheet.map.landmarks[0]
	return [sheet.line_at()[0], sheet.at(Vector2(place.left, place.top))]


func _inside(map: StreetMap, share: Vector2) -> Vector2:
	return map.global_position + map.size * share


func test_the_wheel_moves_the_picture_at_once_and_asks_once_when_it_rests() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	check(not _button(map).visible, "no button on the whole route")
	var at := _inside(map, Vector2(0.3, 0.6))
	var before := _marks(map)
	_wheel(stage, at, 3)
	var moved := _marks(map)
	# Three notches about the pointer: everything is that much further from it.
	var local := at - map.global_position
	for i in 2:
		check(moved[i].distance_to(local + (before[i] - local) * pow(MapGestures.WHEEL, 3)) < 1.0, "about the pointer")
	equal(_asked(stage), [], "nothing while it moves")
	check(_button(map).visible, "the way back")
	await _arrived(map)
	await _rest()
	equal(_asked(stage).size(), 1, "one request for the run of notches")
	check(_asked(stage)[0].has("view"), "for a view")
	for i in 2:
		check(_marks(map)[i].distance_to(moved[i]) < 1.0, "the line and the places stay where they were moved to")
	check(_button(map).visible, "still not the whole route")
	equal(str(_shown(map).attribution_text), "© OpenStreetMap contributors", "credited")


func test_a_drag_moves_and_asks_only_after_it_is_let_go() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	_wheel(stage, _inside(map, Vector2(0.5, 0.5)), 4)
	await _arrived(map)
	await _rest()
	stage.fixture.sent.clear()
	var before := _marks(map)
	var from := _inside(map, Vector2(0.5, 0.5))
	_drag(stage, from, Vector2(60, -40), false)
	for i in 2:
		check(_marks(map)[i].distance_to(before[i] + Vector2(60, -40)) < 1.0, "moved with the hand")
	# Held still for longer than a view rests.
	await _rest()
	equal(_asked(stage), [], "nothing while it is held")
	_mouse(stage, MOUSE_BUTTON_LEFT, from + Vector2(60, -40), false)
	await _arrived(map)
	equal(_asked(stage).size(), 1, "once")
	for i in 2:
		check(_marks(map)[i].distance_to(before[i] + Vector2(60, -40)) < 1.0, "and stays there")


func test_a_view_left_and_come_back_to_is_not_asked_for() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	var from := _inside(map, Vector2(0.5, 0.5))
	_drag(stage, from, Vector2(30, 20), false)
	_motion(stage, from)
	_mouse(stage, MOUSE_BUTTON_LEFT, from, false)
	await _rest()
	equal(_asked(stage), [], "the view is the one that is shown")
	check(not _button(map).visible, "the whole route")


func test_whole_route_brings_it_back_and_goes() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	var before := _marks(map)
	_wheel(stage, _inside(map, Vector2(0.2, 0.2)), 5)
	await _arrived(map)
	stage.fixture.sent.clear()
	check(_button(map).visible, "there")
	var button := _button(map)
	var said := Rect2(map.size - Vector2(220, 24), Vector2(220, 24))
	check(not said.intersects(button.get_rect()), "not on the attribution")
	stage.click(button.get_global_rect().get_center())
	check(not button.visible, "gone at once")
	await _arrived(map)
	await _rest()
	equal(_asked(stage).size(), 1, "asked once")
	check(not _asked(stage)[0].has("view"), "for the whole route")
	for i in 2:
		check(_marks(map)[i].distance_to(before[i]) < 1.0, "as it was")


func test_it_goes_no_further_than_the_core_says() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	var centre := _inside(map, Vector2(0.5, 0.5))
	_wheel(stage, centre, 40)
	var sheet := _sheet(map)
	check(is_equal_approx(sheet.zoom, _shown(map).reach.closer), "as close as it goes")
	await _arrived(map)
	stage.fixture.sent.clear()
	_wheel(stage, centre, 1)
	await _rest()
	equal(_asked(stage), [], "no closer, and nothing asked")
	for i in 20:
		_drag(stage, centre, Vector2(map.size.x * 0.45, 0))
	check(is_equal_approx(sheet.middle.x, _shown(map).reach.left), "no further than the surroundings")
	await _arrived(map)
	_wheel(stage, centre, -40)
	check(not _button(map).visible, "as far out as it goes is the whole route")
	await _arrived(map)
	check(_shown(map).is_whole, "all of it")


func test_the_keys_on_the_map() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	map.grab_focus()
	var sheet := _sheet(map)
	stage.key(KEY_PLUS)
	equal(sheet.zoom, MapGestures.KEY, "+")
	stage.key(KEY_RIGHT)
	check(sheet.middle.x > 0.5, "to the east")
	stage.key(KEY_UP)
	check(sheet.middle.y < 0.5, "to the north")
	stage.key(KEY_MINUS)
	check(sheet.zoom < MapGestures.KEY, "-")
	equal(stage.get_viewport().gui_get_focus_owner(), map, "the arrows stay on the map")
	for code: Key in [KEY_HOME, KEY_0]:
		stage.key(KEY_PLUS)
		stage.key(code)
		check(not _button(map).visible, "the whole route")
		await _arrived(map)


func test_a_pinch_zooms() -> void:
	var stage := await _large()
	var map := _map(stage.shell.popover)
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	var pinch := InputEventMagnifyGesture.new()
	pinch.position = _inside(map, Vector2(0.5, 0.5))
	pinch.factor = 1.3
	stage.push_input(pinch, true)
	check(is_equal_approx(_sheet(map).zoom, 1.3), "as far as the fingers")


func test_on_the_page_a_click_opens_it_large_and_a_drag_does_not() -> void:
	var stage := await _page()
	var map := _map(stage.shell.screen)
	var from := _inside(map, Vector2(0.6, 0.5))
	_drag(stage, from, Vector2(50, 30))
	await stage.frames(3)
	check(stage.shell.popover == null, "a drag opens nothing")
	check(_button(map).visible, "moved")
	await _arrived(map)
	stage.click(from)
	await stage.frames(3)
	check(stage.shell.popover != null, "a click does")
	await _until(func() -> bool: return _shown(_map(stage.shell.popover)) != null, "the large one")
	check(_shown(_map(stage.shell.popover)).is_whole, "which starts with the whole route")
	stage.shell.close_popover()
	await _until(_is_up.bind(stage, false), "the page again")
	(stage.shell.screen.find_child("Open map", true, false) as Button).grab_focus()
	stage.key(KEY_ENTER)
	await stage.frames(3)
	check(stage.shell.popover != null, "so does Enter")


func test_the_page_keeps_its_view() -> void:
	var stage := await _page()
	var map := _map(stage.shell.screen)
	_wheel(stage, _inside(map, Vector2(0.5, 0.5)), 3)
	await _arrived(map)
	var before := _marks(map)
	# The page is made anew.
	stage.fixture._choose_power_source("trainer")
	await stage.frames(8)
	var anew := _map(stage.shell.screen)
	check(anew != map, "anew")
	await _until(func() -> bool: return _shown(anew) != null, "its picture")
	check(_marks(anew)[0].distance_to(before[0]) < 1.0, "the same view")
	check(_button(anew).visible, "with the way back")
	# And again after the large one has had the core's map.
	(stage.shell.screen.find_child("Open map", true, false) as Button).pressed.emit()
	await _until(func() -> bool: return _shown(_map(stage.shell.popover)) != null, "the large one")
	stage.fixture.sent.clear()
	stage.shell.close_popover()
	var is_own := func(c: Dictionary) -> bool:
		return c.has("view") and int(c.width_px) == roundi(_map(stage.shell.screen).size.x)
	await _until(func() -> bool: return _asked(stage).any(is_own), "its view again")
	# Leaving the page forgets it.
	stage.shell.go("home")
	await stage.frames(6)
	stage.shell.go("start")
	await _until(_is_up.bind(stage, false), "the page again")
	check(_shown(_map(stage.shell.screen)).is_whole, "from the start")


func test_a_page_that_scrolls_keeps_the_wheel() -> void:
	var stage := await _page(Vector2i(1100, 520))
	var map := _map(stage.shell.screen)
	check(MapGestures.scrolls_around(map), "the page has something to scroll")
	var scroll := map.find_parent("*") as Node
	while not scroll is ScrollContainer:
		scroll = scroll.get_parent()
	var was := (scroll as ScrollContainer).scroll_vertical
	_wheel(stage, _inside(map, Vector2(0.5, 0.2)), -3)
	await stage.frames(3)
	check((scroll as ScrollContainer).scroll_vertical > was, "the page has scrolled")
	equal(_sheet(map).zoom, 1.0, "and the map is as it was")


func test_the_picker_s_map_is_zoomed_as_well() -> void:
	var stage := await _page()
	for button: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if button.get_meta("focus_key", "") == "route":
			button.pressed.emit()
	await _until(_is_up.bind(stage, true), "the picker's map")
	await stage.frames(4)
	var map := _map(stage.shell.popover)
	check(not MapGestures.scrolls_around(map), "nothing scrolls around it")
	_wheel(stage, _inside(map, Vector2(0.5, 0.5)), 2)
	check(_sheet(map).zoom > 1.0, "zoomed")
	await _arrived(map)
	check(_button(map).visible, "with the way back")
