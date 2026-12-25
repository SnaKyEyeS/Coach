extends Screen
## Before the ride: what is about to be ridden on the left (the workout, or for
## a free ride the chosen world and route), and on the right the devices, the
## options and Start. Reads `preparation` and `chosen_route`.


func watched() -> Array[String]:
	return ["preparation", "chosen_route"]


func layout_key() -> String:
	var width := "narrow" if size.x < Tokens.ONE_COLUMN else "wide"
	# The column fits from about this height on.
	return width + (" short" if size.y < 600 else "")


func escape() -> void:
	shell.go("home")


## The map of the streets is closed when the page is not looked at.
func _exit_tree() -> void:
	StreetMap.close(core)


func compose() -> Control:
	var preparation := core.object("preparation")
	if preparation.is_empty():
		return UI.margin(UI.label("Waiting for the core…", "Muted"), 24, 24)
	var narrow := layout_key().begins_with("narrow")
	var route: Variant = core.object("chosen_route").get("route")
	var free := PreRideColumn.is_free(preparation)
	if not (free and route != null and _is_on_the_streets(route)):
		StreetMap.close(core)
	var left := _place(route) if free and route != null else _ride(preparation)
	var right := PreRideColumn.new(preparation, route, core, shell.is_ready_for_commands())
	right.devices_wanted.connect(func() -> void: shell.go("devices"))
	right.picker_wanted.connect(open_picker)
	if layout_key().ends_with("short"):
		right.start_first()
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
		left.size_flags_vertical = Control.SIZE_EXPAND_FILL if free else Control.SIZE_SHRINK_BEGIN
	var page := UI.margin(columns, 24, 24)
	page.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var scroll := UI.scroll(page)
	scroll.set_meta("scroll_key", "page")
	return scroll


static func _is_on_the_streets(route: Dictionary) -> bool:
	return route.world_id == null and route.preview != null and route.preview.track != null


func _place(route: Dictionary) -> Control:
	var view := ChosenRouteView.new(route, core)
	view.world_wanted.connect(open_picker.bind(WorldPicker))
	view.route_wanted.connect(open_picker.bind(RoutePicker))
	view.map_wanted.connect(open_map.bind(route))
	return UI.vbox(8, [_back(), UI.expand_down(view)])


func _back() -> Control:
	var back := UI.button("‹ Calendar", "Back", func() -> void: shell.go("home"))
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	return back


func _ride(preparation: Dictionary) -> Control:
	# The tests of FTP have their own page, which brings its way back.
	var test_page: Variant = preparation.get("test_page")
	if test_page is Dictionary:
		const FtpChoice := preload("res://ui/screens/ftp/ftp_choice.gd")
		var popup := preload("res://ui/components/ride_popup.gd")
		var tests := FtpChoice.new(test_page, core.object("rider").get("past_tests", []),
			size.x < Tokens.NARROW, size.y < 660.0)
		tests.back_wanted.connect(func() -> void: shell.go("home"))
		tests.command_wanted.connect(shell.carry_out)
		tests.ride_wanted.connect(func(id: String) -> void: popup.open(shell, core, id))
		return tests
	var back := _back()
	var ride: Variant = preparation.get("ride")
	if not ride:
		return UI.vbox(8, [back, UI.label("Nothing chosen", "H1"),
			UI.paragraph("Choose a session in the calendar.", "Muted")])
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


## Shows the road's map large over the page.
func open_map(route: Dictionary) -> void:
	var large := LargeMap.new(route, core, get_viewport_rect().size)
	var layer := Popover.new(large, large.width)
	large.done.connect(shell.close_popover)
	var proxy := core
	var tree := get_tree()
	layer.closed.connect(func() -> void:
		StreetMap.hand_back(proxy, tree)
		if is_instance_valid(self):
			_back_to_map.call_deferred())
	shell.open_popover(layer)


## The keyboard returns to where it was.
func _back_to_map() -> void:
	var cover := find_child("Open map", true, false) as Button
	if cover and cover.is_visible_in_tree():
		cover.grab_focus()


## Opens a picker over the page; the core fills it while it is open.
func open_picker(kind: GDScript) -> void:
	var picker: Picker = kind.new(shell)
	var layer := Popover.new(picker, Picker.WIDTH)
	var proxy := core
	picker.done.connect(shell.close_popover)
	layer.closed.connect(func() -> void: proxy.act("close_routes"))
	shell.open_popover(layer)
	core.act("open_routes")
