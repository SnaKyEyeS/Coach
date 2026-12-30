extends Screen
## Before the ride: what is about to be ridden on the left (the workout, or for
## a free ride and a race the chosen world and route), and on the right the
## devices, for a race its card, the options and Start. Reads `preparation`,
## `chosen_route` and `race_setup`.

const RaceCard := preload("res://ui/screens/start/race_card.gd")
const RidersPopup := preload("res://ui/screens/start/riders_popup.gd")
## The question the race's card asks, kept across rebuilds (see there).
var _asking := {}


func _ready() -> void:
	super()
	# Another world or route was asked for: its picker is open at once, and not
	# again when the page is made anew.
	if args.get("picker", false):
		args.erase("picker")
		open_picker.call_deferred(WorldPicker)


func watched() -> Array[String]:
	return ["preparation", "chosen_route", "race_setup"]


func layout_key() -> String:
	var width := "narrow" if size.x < Tokens.ONE_COLUMN else "wide"
	# The column fits from about this height on.
	return width + (" short" if size.y < 600 else "")


## A question is taken back first.
func escape() -> void:
	if RaceCard.is_asking(_asking):
		RaceCard.take_back(_asking)
		queue_refresh()
	else:
		shell.go("home")


## The map of the streets is closed when the page is not looked at.
func _exit_tree() -> void:
	StreetMap.close(core)


func page_width() -> String:
	return "wide"


## In a high window the race's pictures keep their shape.
func page_height() -> float:
	return Tokens.PAGE_TALL


func compose() -> Control:
	var preparation := core.object("preparation")
	if preparation.is_empty():
		return UI.margin(UI.label("Loading…", "Muted"), 24, 24)
	var narrow := layout_key().begins_with("narrow")
	var route: Variant = core.object("chosen_route").get("route")
	var is_race := PreRideColumn.is_race(preparation)
	var on_road := is_race or PreRideColumn.is_free(preparation)
	var race := _race() if is_race else null
	# A pop-up that holds the map has it for its own route.
	if not (on_road and route != null and _is_on_the_streets(route)) and not StreetMap.is_held(core):
		StreetMap.close(core)
	var left := _place(route, race) if on_road and route != null else _ride(preparation)
	var right := PreRideColumn.new(preparation, route, core, shell.is_ready_for_commands(),
		_race_card(race, preparation.get("missing", [])) if race != null else null)
	right.devices_wanted.connect(func() -> void: shell.go("devices"))
	right.rider_wanted.connect(func() -> void: shell.go("rider"))
	right.start_wanted.connect(shell.start_ride)
	right.picker_wanted.connect(open_picker)
	if layout_key().ends_with("short"):
		right.start_first()
	elif is_race:
		# A race's column is the longer one: where it does not fit, as in a low
		# window or with a device that is not ready, Start comes first too.
		# Asked at every size: the first ones, before its lines have wrapped, are
		# far too tall.
		right.resized.connect(func() -> void: right.start_first(right.size.y > size.y - 32.0))
	var columns: BoxContainer = BoxContainer.new()
	columns.vertical = narrow
	columns.add_theme_constant_override("separation", 24)
	columns.add_child(UI.expand(left))
	columns.add_child(right)
	if layout_key() == "narrow short":
		columns.move_child(right, 0)
	if not narrow:
		right.custom_minimum_size.x = 360
		right.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
		# The place takes the page's height; a workout stands at its top.
		left.size_flags_vertical = Control.SIZE_EXPAND_FILL if on_road else Control.SIZE_SHRINK_BEGIN
		# A race's column may be taller than the window: the place then keeps to
		# the window, and its profile in sight.
		if is_race:
			left.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
			left.custom_minimum_size.y = minf(size.y, Tokens.PAGE_TALL) - 32.0
	var page := UI.margin(columns, 24, 16 if is_race else 24)
	page.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var scroll := UI.scroll(page)
	scroll.set_meta("scroll_key", "page")
	return scroll


static func _is_on_the_streets(route: Dictionary) -> bool:
	return route.world_id == null and route.preview != null and route.preview.track != null


func _race() -> CoreTypes.RaceSetup:
	var state := CoreTypes.race_setup(core)
	return null if state == null else state.race


func _race_card(race: CoreTypes.RaceSetup, said: Array) -> Control:
	var card := RaceCard.new(race, core, shell.is_ready_for_commands(), _asking, said)
	card.command_wanted.connect(shell.carry_out)
	card.asked.connect(queue_refresh)
	card.riders_wanted.connect(open_riders)
	return card


func _place(route: Dictionary, race: CoreTypes.RaceSetup) -> Control:
	var view: ChosenRouteView
	if race != null:
		view = ChosenRouteView.new(route, core, race.about_text, race.raw.figures, "Race", race)
	else:
		var free := PreRideColumn.is_free(core.object("preparation"))
		view = ChosenRouteView.new(route, core, "", [], "Free ride" if free else "")
	view.world_wanted.connect(open_picker.bind(WorldPicker))
	view.route_wanted.connect(open_picker.bind(RoutePicker))
	view.map_wanted.connect(open_map.bind(route, race))
	return UI.vbox(8, [_back(), UI.expand_down(view)])


func _back() -> Control:
	var back := UI.button("‹ Home", "Back", func() -> void: shell.go("home"))
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	return back


func _ride(preparation: Dictionary) -> Control:
	# The tests of FTP have their own page, which brings its way back.
	var test_page: Variant = preparation.get("test_page")
	if test_page is Dictionary:
		const FtpChoice := preload("res://ui/screens/ftp/ftp_choice.gd")
		var popup := preload("res://ui/components/ride_popup.gd")
		var tests := FtpChoice.new(test_page, size.x < Tokens.NARROW, size.y < 660.0)
		tests.back_wanted.connect(func() -> void: shell.go("home"))
		tests.command_wanted.connect(shell.carry_out)
		tests.ride_wanted.connect(func(id: String) -> void: popup.open(shell, core, id))
		return tests
	var back := _back()
	var ride: Variant = preparation.get("ride")
	if not ride:
		return UI.vbox(8, [back, UI.label("Nothing chosen", "H1"),
			UI.paragraph("Choose a session in the calendar, or start any ride from Home.", "Muted")])
	var workout: Variant = ride.get("workout")
	var facts := PackedStringArray()
	if workout:
		facts.append(str(workout.facts_text))
	if ride.get("planned_date_text"):
		facts.append("planned for " + ride.planned_date_text)
	var head := UI.vbox(8, [back, UI.paragraph(ride.title, "H1", 1.2), UI.paragraph(" · ".join(facts), "Muted")])
	var box := UI.vbox(20, [head])
	if workout:
		var profile := ProfileView.new(workout.blocks, 180, 3.0, 3.0, "Workout profile")
		var frame := PanelContainer.new()
		frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(
			ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line"), 10), Tokens.PADDING.inset + 1,
			Tokens.PADDING.inset + 1))
		frame.add_child(profile)
		box.add_child(frame)
		var rows := UI.vbox(12)
		for line in workout.get("lines", []):
			var length := UI.label(str(line.length), "Muted")
			length.custom_minimum_size.x = 90
			var what := Format.text(line, "cue")
			if line.get("cadence"):
				what += " · " + str(line.cadence)
			var target := UI.label(str(line.target), "")
			target.custom_minimum_size.x = 130
			target.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
			rows.add_child(UI.hbox(16, [length, UI.paragraph(what, "", 1.4), target]))
		box.add_child(rows)
		if workout.get("problem_text"):
			box.add_child(UI.paragraph(str(workout.problem_text), "Muted"))
	return box


## Shows the riders and their attacks over the page.
func open_riders() -> void:
	var riders := RidersPopup.new(core, get_viewport_rect().size)
	var layer := Popover.new(riders, RidersPopup.WIDTH)
	riders.done.connect(shell.close_popover)
	shell.open_popover(layer)


## Shows the road's map large over the page.
func open_map(route: Dictionary, race: CoreTypes.RaceSetup = null) -> void:
	var large := LargeMap.new(route, core, get_viewport_rect().size,
		RouteMap.Ends.UNMARKED if race == null else ChosenRouteView.ends_of(race))
	var layer := Popover.new(large, large.width)
	large.done.connect(shell.close_popover)
	var proxy := core
	var tree := get_tree()
	layer.closed.connect(func() -> void: StreetMap.hand_back(proxy, tree))
	shell.open_popover(layer)


## Opens a picker over the page; the core fills it while it is open.
func open_picker(kind: GDScript) -> void:
	var picker: Picker = kind.new(shell)
	var layer := Popover.new(picker, Picker.WIDTH)
	var proxy := core
	picker.done.connect(shell.close_popover)
	layer.closed.connect(func() -> void: proxy.act("close_routes"))
	shell.open_popover(layer)
	core.act("open_routes")
