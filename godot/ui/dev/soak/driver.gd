extends RealCase
## The hand in the interface of a soak run (`godot/soak.sh`): the real interface over the
## real host, in a viewport of its own as the tests have it. It does one thing at a time,
## as told over a socket by `soak.py`, by the buttons and keys that a rider has, and says
## how it went. What no rider's hand reaches (a kill, the stand-in services) is not done
## here but by `soak.py`, from outside.
##
## Messages are one JSON value a line: `{"do": name, "args": {}}` one way; `{"done": name,
## "failures": [], "facts": {}}` and, every ten seconds, `{"counters": {}}` the other.

const WorldPreparer := preload("res://ui/screens/ride/world_preparer.gd")

var _preparer: WorldPreparer
var _line := StreamPeerTCP.new()
var _incoming := ""


func _ready() -> void:
	var port := 0
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--soak-port="):
			port = int(argument.trim_prefix("--soak-port="))
	# As `main.gd` sets them, so that what is measured is what the app does.
	OS.low_processor_usage_mode = true
	OS.low_processor_usage_mode_sleep_usec = 16000
	_line.connect_to_host("127.0.0.1", port)
	while _line.get_status() == StreamPeerTCP.STATUS_CONNECTING:
		_line.poll()
		await get_tree().process_frame
	await open_real("data")
	if _stage.core.is_real() and WorldSlot.can_draw():
		_preparer = WorldPreparer.new(_stage.shell)
		add_child(_preparer)
	RenderingServer.viewport_set_measure_render_time(_stage.get_viewport_rid(), true)
	var clock := Timer.new()
	clock.wait_time = 10.0
	clock.autostart = true
	clock.timeout.connect(func() -> void: _say({"counters": _counters()}))
	add_child(clock)
	_answer("open", {})
	_serve()


func _serve() -> void:
	while true:
		var message: Variant = await _next()
		if message == null:
			get_tree().quit()
			return
		var verb := str(message["do"])
		var facts: Dictionary = await call("_do_" + verb, message.get("args", {}))
		_answer(verb, facts)


## The next order; none once the other end is gone.
func _next() -> Variant:
	while true:
		var end := _incoming.find("\n")
		if end >= 0:
			var line := _incoming.substr(0, end)
			_incoming = _incoming.substr(end + 1)
			return JSON.parse_string(line)
		_line.poll()
		if _line.get_status() != StreamPeerTCP.STATUS_CONNECTED:
			return null
		var there := _line.get_available_bytes()
		if there > 0:
			_incoming += _line.get_utf8_string(there)
		else:
			await get_tree().process_frame
	return null


func _say(message: Dictionary) -> void:
	_line.put_data((JSON.stringify(message) + "\n").to_utf8_buffer())


func _answer(verb: String, facts: Dictionary) -> void:
	_say({"done": verb, "failures": failures.duplicate(), "facts": facts})
	failures.clear()


func _counters() -> Dictionary:
	var viewport := _stage.get_viewport_rid()
	var said := _nodes_of(_stage.shell.coach_panel._messages) - 1
	return {
		"objects": Performance.get_monitor(Performance.OBJECT_COUNT),
		"nodes": Performance.get_monitor(Performance.OBJECT_NODE_COUNT),
		# The conversation that is open stands in the drawer whole, also while that is
		# closed: it grows with what is said, and `do_rounds` tells whether it leaks.
		"conversation_nodes": said,
		"other_nodes": Performance.get_monitor(Performance.OBJECT_NODE_COUNT) - said,
		"orphans": Performance.get_monitor(Performance.OBJECT_ORPHAN_NODE_COUNT),
		"resources": Performance.get_monitor(Performance.OBJECT_RESOURCE_COUNT),
		"static_mb": Performance.get_monitor(Performance.MEMORY_STATIC) / 1e6,
		"video_mb": Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1e6,
		"process_ms": Performance.get_monitor(Performance.TIME_PROCESS) * 1000.0,
		"draw_cpu_ms": RenderingServer.viewport_get_measured_render_time_cpu(viewport),
		"draw_gpu_ms": RenderingServer.viewport_get_measured_render_time_gpu(viewport),
		"fps": Performance.get_monitor(Performance.TIME_FPS),
	}


func _nodes_of(node: Node) -> int:
	var count := 1
	for child in node.get_children(true):
		count += _nodes_of(child)
	return count


# What a rider does.


func _go(page: String, args := {}) -> void:
	_stage.shell.close_popover()
	_stage.shell.toggle_coach(false)
	_stage.shell.go(page, args)
	await _stage.frames(8)


## Presses, once the button is there and takes it.
func _tap(what: String, seconds := 20.0) -> bool:
	var found := func() -> BaseButton:
		var button := button_of(what)
		return button if button else _stage.find_text(what) as BaseButton
	if not await until(func() -> bool:
			var button: BaseButton = found.call()
			return button != null and not button.disabled, "can be pressed: " + what, seconds):
		return false
	(found.call() as BaseButton).pressed.emit()
	await _stage.frames(5)
	return true


func _act(command: String, args: Variant = null) -> Dictionary:
	var result: Dictionary = await _stage.core.act(command, args)
	check(result.get("ok", false), "%s: %s" % [command, result.get("failure")])
	return result.get("answer", {}) if result.get("answer") is Dictionary else {}


## The page at which the counters are compared with each other: one that does not grow
## with what has been ridden.
func _do_rest(_args: Dictionary) -> Dictionary:
	await _go("devices")
	await get_tree().create_timer(3.0).timeout
	var counted := _counters()
	# What is in no tree, by name: only while no world is being made of such parts.
	if counted.orphans > 0 and _stage.shell._preparing.is_empty():
		for id in Node.get_orphan_node_ids():
			var node := instance_from_id(id) as Node
			if node and node.get_parent() == null:
				var script := node.get_script() as Script
				print("orphan: ", node.get_class(), " ", node.name, " ", script.resource_path if script else "",
					" with ", node.get_child_count(), " below")
	return counted


func _do_go(args: Dictionary) -> Dictionary:
	await _go(args.page)
	await get_tree().create_timer(float(args.get("seconds", 2.0))).timeout
	return {}


## A ride under way, from the page before it. `kind` is workout, free, world, race or ftp.
func _do_start_ride(args: Dictionary) -> Dictionary:
	var core := _stage.core
	await _go("home")
	match args.kind:
		"workout":
			# The list of the library, and "Ride" on the row of one.
			await _go("workouts")
			var rows := func() -> Array:
				return _stage.shell.screen.find_children("Ride", "Button", true, false)
			await until(func() -> bool: return not rows.call().is_empty(), "a workout to ride")
			if rows.call().is_empty():
				return {}
			var at: int = int(args.get("row", 0)) % rows.call().size()
			(rows.call()[at] as Button).pressed.emit()
		"free", "world":
			await _act("choose", {"ride": "free"})
			var place := {"world_id": args.world, "route_id": "main"} if args.kind == "world" \
				else {"world_id": null, "route_id": "flat"}
			await _act("choose_route", place)
			_stage.shell.go("start")
		"race":
			await _act("choose", {"ride": "race"})
			await _act("choose_route", {"world_id": args.world, "route_id": "main"})
			await _act("set_race_roll_out", {"metres": args.roll_out})
			_stage.shell.go("start")
		"ftp":
			await _act("choose", {"ride": {"ftp_test": "ramp"}})
			_stage.shell.go("start")
	if not await until(func() -> bool: return _stage.shell.screen_name == "start", "before the ride", 30.0):
		return {}
	await _stage.frames(8)
	var began := Time.get_ticks_msec()
	if not await _tap("Start", 90.0):
		return {}
	if not await until(func() -> bool: return _stage.shell.screen_name == "ride" and not live().is_empty(),
			"the ride screen", 400.0):
		return {}
	if live().get("progress") == "ready":
		_stage.press("Start now")
	await until(func() -> bool: return live().get("progress") == "riding", "the clock runs", 60.0)
	return {"load_s": (Time.get_ticks_msec() - began) / 1000.0}


## Every page, the drawer's pages and the pop-ups, `rounds` times over data that nobody
## changes meanwhile, and the counters at rest after each round: what grows here is a leak
## and not more to show. No world is made ahead meanwhile: its parts would be counted.
func _do_rounds(args: Dictionary) -> Dictionary:
	var counted := []
	var shell := _stage.shell
	var talk := shell.chat.shown_conversation()
	if _preparer:
		_preparer.set_process(false)
		if _preparer._working:
			_preparer._stop()
	for i in int(args.rounds):
		for page: String in ["home", "calendar", "workouts", "plans"] + SettingsPage.ids():
			await _go(page)
			# What a card or a row opens.
			for card: SessionCard in shell.screen.find_children("*", "BaseButton", true, false).filter(
					func(node: Node) -> bool: return node is SessionCard).slice(0, 2):
				if is_instance_valid(card):
					card.pressed.emit()
					await _stage.frames(6)
					shell.close_popover()
					await _stage.frames(2)
		for plan: Dictionary in _plans().slice(0, 1):
			await _go("plan", {"open": {"open_plan": {"id": plan.id}}})
			await _go("plan_grid", {"open": {"open_plan_grid": {"id": plan.id}}})
		for choice: Variant in ["free", "race", {"ftp_test": "ramp"}]:
			await _act("choose", {"ride": choice})
			await _go("start")
		await _go("workouts")
		(shell.screen.find_child("New", true, false) as Button).pressed.emit()
		if await until(func() -> bool: return shell.editor_dialog != null, "the editor", 20.0):
			await _stage.frames(5)
			await _act("close_workout_editor")
			shell.close_editor()
		await _go("home")
		shell.open_ride_menu()
		await _stage.frames(5)
		shell.close_popover()
		shell.toggle_coach(true)
		for view in ["earlier", "notes", "talk"]:
			shell.coach_panel.show_view(view)
			await _stage.frames(6)
		if talk:
			# Another conversation takes its place, and it comes back.
			shell.chat.start_anew()
			await until(func() -> bool: return shell.chat.turns.is_empty(), "a new conversation", 20.0)
			await _stage.frames(6)
			shell.chat.open(talk)
			await until(func() -> bool: return not shell.chat.turns.is_empty(), "the one before", 20.0)
			await _stage.frames(6)
		counted.append(await _do_rest({}))
	if _preparer:
		_preparer.set_process(true)
	return {"rounds": counted}


## Presses a key of the ride. N is held back where the workout could then be over within
## `left_s`, the most that is still to be ridden: past its last step it asks to end the ride, as
## `_do_skip_to_the_end` has it do.
func _do_key(args: Dictionary) -> Dictionary:
	var code: Key = OS.find_keycode_from_string(args.key)
	if not check_ride("before " + args.key):
		return {}
	if code == KEY_N and _left_after_skip() <= float(args.left_s):
		return {"held_back": true}
	_stage.key(code)
	await get_tree().create_timer(0.7).timeout
	return {}


## Whether the ride is still on screen and not over.
func check_ride(when: String) -> bool:
	var stage: Variant = _stage.core.content("ride")
	var is_on: bool = _stage.shell.screen_name == "ride" and stage is String and stage == "riding"
	check(is_on, "the ride goes on, %s; the screen says:\n%s" % [when, "" if is_on else _stage.texts()])
	return is_on


## The steps after this one, in seconds; 0 in a ride without.
func _left_after_skip() -> float:
	var ride := CoreTypes.RideSetup.new(_stage.core.object("ride_setup").ride)
	var step: Variant = live().get("step")
	if ride.workout == null or step == null:
		return 0.0
	return ride.workout.steps.slice(int(step) + 1).reduce(
		func(sum: float, one: CoreTypes.RideStep) -> float: return sum + one.length.s, 0.0)


## N, step after step: on the last one it asks, as before every end, and with the yes the
## workout is done and the ride saved.
func _do_skip_to_the_end(_args: Dictionary) -> Dictionary:
	var steps: int = CoreTypes.RideSetup.new(_stage.core.object("ride_setup").ride).workout.steps.size()
	for i in steps:
		# A step is not skipped in its first second.
		await get_tree().create_timer(1.5).timeout
		if not check_ride("on step %d of %d" % [i + 1, steps]):
			return {}
		equal(int(live().step), i, "each N is one step")
		_stage.key(KEY_N)
	if not await until(func() -> bool: return says("End the ride?"), "asked before the end", 10.0):
		return {}
	check_ride("while it is asked")
	await _tap("save")
	await until(func() -> bool: return says("Ride saved"), "saved", 60.0)
	return {}


func _do_pause(_args: Dictionary) -> Dictionary:
	_stage.key(KEY_SPACE)
	await until(func() -> bool: return button_of("go_on") != null, "paused, with the way on", 15.0)
	return {}


func _do_resume(_args: Dictionary) -> Dictionary:
	if await _tap("go_on"):
		await until(func() -> bool: return live().get("progress") == "riding", "the clock runs again", 15.0)
	return {}


## Ends the ride on screen: `how` is save or discard.
func _do_end_ride(args: Dictionary) -> Dictionary:
	if button_of("go_on") == null:
		await _do_pause({})
	var ridden: Variant = live().get("elapsed", {}).get("s")
	if not await _tap("End ride"):
		return {}
	if args.how == "discard":
		await _tap("discard")
		await _tap("yes discard")
		await until(func() -> bool: return says("Ride discarded"), "discarded", 30.0)
	else:
		await _tap("save")
		# A test says that it is the test that was saved.
		await until(func() -> bool: return says("Ride saved") or says("Test saved"), "saved", 60.0)
	return {"elapsed_s": ridden}


## The page after a saved ride: how it felt, the effort, a note, and "Done".
func _do_summary(args: Dictionary) -> Dictionary:
	if not await until(func() -> bool: return _stage.find_text("Done") != null, "the summary", 30.0):
		return {}
	var feels := _stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(node: Node) -> bool: return str(node.get_meta("focus_key", "")).begins_with("feel "))
	if not feels.is_empty():
		(feels[int(args.feel) % feels.size()] as BaseButton).pressed.emit()
		await _stage.frames(10)
	var effort := button_of("effort %d" % int(args.effort))
	if effort and not effort.disabled:
		effort.pressed.emit()
		await _stage.frames(10)
	var note: Node = _stage.shell.screen.find_child("Note", true, false)
	if note:
		var edit := note.find_children("*", "LineEdit", true, false)
		if not edit.is_empty():
			(edit[0] as LineEdit).text = args.note
			(edit[0] as LineEdit).text_changed.emit(args.note)
			(edit[0] as LineEdit).text_submitted.emit(args.note)
			await _stage.frames(10)
	if args.prepare:
		await _tap("Prepare…")
		await until(func() -> bool: return says("Ready for Strava"), "the file for Strava", 20.0)
		_stage.shell.close_popover()
		await until(func() -> bool: return not says("Ready for Strava"), "it is put away", 10.0)
	await _tap("Done")
	await until(func() -> bool: return _stage.shell.screen_name != "ride", "back from the ride", 20.0)
	return {"rated": not feels.is_empty()}


## After the interface was killed: the ride that goes on is on screen again.
func _do_find_ride(_args: Dictionary) -> Dictionary:
	await until(func() -> bool: return _stage.shell.screen_name == "ride" and not live().is_empty(),
		"the ride is found again", 60.0)
	return {"progress": live().get("progress")}


## After the host was killed: the ride it left is carried on or saved.
func _do_recover(args: Dictionary) -> Dictionary:
	if not await until(func() -> bool: return _stage.shell.screen_name == "recover", "the interrupted ride", 90.0):
		return {}
	if args.how == "save":
		await _tap("Save ride", 40.0)
		await until(func() -> bool: return _stage.shell.screen_name != "recover", "saved", 40.0)
		return {}
	await _tap("Carry on where it stopped", 40.0)
	await until(func() -> bool: return _stage.shell.screen_name == "ride" and not live().is_empty(), "carried on", 60.0)
	await until(func() -> bool: return live().get("progress") == "riding", "it goes on as he pedals", 60.0)
	return {}


## The host has gone and another is there.
func _do_reconnected(_args: Dictionary) -> Dictionary:
	await until(func() -> bool: return _stage.core.status() == "ready", "a host again", 90.0)
	await _stage.frames(20)
	return {}


func _remembered() -> Array:
	return _stage.core.object("devices").get("remembered", [])


func _all_connected() -> bool:
	var connected := _remembered().filter(func(d: Dictionary) -> bool: return d.connection == "connected")
	return connected.size() >= 3


## Forgets a sensor on the Devices page, searches and takes it again.
func _do_devices(args: Dictionary) -> Dictionary:
	await _go("devices")
	await until(_all_connected, "the three connected", 60.0)
	var address: String = args.address
	if not await _tap("forget " + address):
		return {}
	var yes := button_of("yes " + address)
	if yes:
		yes.pressed.emit()
	await until(func() -> bool: return _remembered().size() == 2, "forgotten", 20.0)
	await _take_again(address)
	return {}


func _take_again(address: String) -> void:
	var core := _stage.core
	# A search under way does not tell of them again: a new one does.
	if core.object("devices").get("search") == "searching":
		await _act("stop_search")
		await until(func() -> bool: return core.object("devices").get("search") != "searching", "the search stopped", 20.0)
	await _act("search_devices")
	await until(func() -> bool:
		return core.object("devices").get("nearby", []).any(
			func(found: Dictionary) -> bool: return found.address == address), "found again", 60.0)
	await _act("remember_device", {"address": address})
	await until(_all_connected, "connected again", 60.0)
	await _act("stop_search")


## In the middle of a ride, over the wire: the ride's screen has no way to the devices,
## and a simulated device cannot drop by itself in a real host.
func _do_devices_in_ride(args: Dictionary) -> Dictionary:
	await _act("forget_device", {"address": args.address})
	await until(func() -> bool: return _remembered().size() == 2, "forgotten in the ride", 20.0)
	await get_tree().create_timer(5.0).timeout
	await _take_again(args.address)
	return {}


## A ride's file is brought in as a file dropped on the window is, and the question
## whether it was today's session is answered.
func _do_import_ride(args: Dictionary) -> Dictionary:
	await _go("calendar")
	_stage.shell.drop_files(PackedStringArray([args.path]))
	var question := func() -> Variant: return _stage.core.object("link_question").get("question")
	if not args.asked:
		await get_tree().create_timer(5.0).timeout
		check(not (question.call() is Dictionary), "no question where the day has several sessions")
		return {}
	if not await until(func() -> bool: return question.call() is Dictionary, "asked about the ride", 30.0):
		return {}
	await until(func() -> bool: return _stage.shell.link_card.visible, "the card", 10.0)
	await _stage.frames(5)
	var card := _stage.shell.link_card
	var link: BaseButton
	for button: BaseButton in card.find_children("*", "Button", true, false):
		if button.is_visible_in_tree() and not button.disabled and button.name != "PutOff" \
				and (button as Button).text.begins_with("Link"):
			link = button
	if args.link:
		check(link != null, "the card offers to link: " + _stage.texts())
		if link:
			link.pressed.emit()
	else:
		# Refused and not only closed: a ride left open would hold back the next question.
		var refuse: Variant = question.call().get("refuse")
		check(refuse != null, "the card offers to say it was not")
		if refuse != null:
			await _tap(str(refuse.label))
	await until(func() -> bool: return not (question.call() is Dictionary), "answered", 20.0)
	return {}


func _plans() -> Array:
	return _stage.core.object("plan").get("plans", [])


func _do_follow_plan(args: Dictionary) -> Dictionary:
	await _act("import_file", {"path": args.path})
	await _go("plans")
	var mine := func() -> Array:
		return _plans().filter(func(plan: Dictionary) -> bool: return plan.name == args.name)
	if not await until(func() -> bool: return not mine.call().is_empty(), "the plan is listed", 20.0):
		return {}
	var id := str(mine.call()[0].id)
	await _tap("more " + id)
	await _tap("Follow…")
	await until(func() -> bool: return says("Starts on Monday"), "the dialog", 30.0)
	await _tap("follow go")
	await until(func() -> bool: return says("Following · week") or says("Begins "), "followed", 30.0)
	return {"id": id}


func _do_stop_plan(args: Dictionary) -> Dictionary:
	await _go("plan", {"open": {"open_plan": {"id": args.id}}})
	await _tap("plan menu")
	await _tap("Stop following")
	await _tap("yes")
	await until(func() -> bool: return says("Follow this plan…"), "stopped", 30.0)
	await _go("plans")
	await _act("delete_plan", {"id": args.id})
	return {}


## A session of the calendar is carried to the next day and put back with "Undo".
func _do_drag(args: Dictionary) -> Dictionary:
	await _go("calendar")
	# A notice lies over the page: put away, as a rider would before he drags there.
	for node in _stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")).begins_with("dismiss "):
			(node as BaseButton).pressed.emit()
	await _stage.frames(5)
	var today := Time.get_date_string_from_system()
	var movable := func() -> Array:
		return _stage.shell.screen.find_children("*", "BaseButton", true, false).filter(func(node: Node) -> bool:
			return node is SessionCard and (node as SessionCard).card.get("ride") == null \
				and (node as SessionCard).card.get("drag") != null)
	var days := func() -> Array:
		return _stage.shell.screen.find_children("*", "PanelContainer", true, false).filter(
			func(node: Node) -> bool: return str(node.get_meta("date", "")) > today)
	await _stage.frames(10)
	if movable.call().is_empty() or days.call().is_empty():
		return {"moved": false}
	var from: SessionCard = movable.call()[int(args.pick) % movable.call().size()]
	var session := str(from.card.session)
	var date_of := func() -> String:
		for card: SessionCard in movable.call():
			if str(card.card.session) == session:
				var node: Node = card
				while node and not node.has_meta("date"):
					node = node.get_parent()
				return str(node.get_meta("date"))
		return ""
	var holder: Node = from.get_parent()
	# The one that scrolls up and down, as the drag itself looks for it.
	while holder and not (holder is ScrollContainer
			and (holder as ScrollContainer).vertical_scroll_mode != ScrollContainer.SCROLL_MODE_DISABLED):
		holder = holder.get_parent()
	var shown := Rect2(Vector2.ZERO, _stage.size_2d_override)
	if holder:
		# To the middle: near an edge the page scrolls by itself while something is carried.
		shown = (holder as Control).get_global_rect()
		(holder as ScrollContainer).scroll_vertical += int(middle_of(from).y - shown.get_center().y)
		await _stage.frames(8)
		shown = shown.grow_individual(0, -80, 0, -80)
	var before: String = date_of.call()
	# A day on screen, so that the pointer can be there.
	var places: Array = days.call().filter(func(node: Control) -> bool:
		return str(node.get_meta("date")) != before and shown.has_point(middle_of(node)))
	if before <= "" or places.is_empty() or not shown.has_point(middle_of(from)):
		return {"moved": false}
	var to: Control = places[int(args.pick) % mini(places.size(), 5)]
	var at := middle_of(to)
	var target := str(to.get_meta("date"))
	await carry(_stage, from, at)
	await let_go(_stage, at)
	if not await until(func() -> bool: return date_of.call() not in ["", before], "moved from %s to %s" % [before, target], 15.0):
		return {"moved": false}
	await _tap("Undo")
	await until(func() -> bool: return date_of.call() == before, "put back", 15.0)
	return {"moved": true}


func _editor() -> Dictionary:
	var editor: Variant = _stage.core.object("workout_editor").get("editor")
	return editor if editor is Dictionary else {}


## A workout is made in the editor, saved, opened again, changed, saved and deleted.
func _do_editor(args: Dictionary) -> Dictionary:
	await _go("workouts")
	var named := func(node: String) -> Node:
		var dialog: Node = _stage.shell.editor_dialog
		return (dialog if dialog else _stage.shell.screen).find_child(node, true, false)
	var id := ""
	var name_now: String = args.name
	for round_of in 2:
		if round_of == 0:
			(named.call("New") as Button).pressed.emit()
		else:
			await _act("open_workout_editor", {"of": {"edit": id}})
			_stage.shell.show_editor()
		if not await until(func() -> bool: return _stage.shell.editor_dialog != null and not _editor().is_empty(),
				"the editor", 20.0):
			return {}
		await _stage.frames(5)
		var field := named.call("Name") as LineEdit
		field.text = name_now
		field.text_changed.emit(name_now)
		(named.call("Adds").get_child(round_of + 1) as Button).pressed.emit()
		await _stage.frames(15)
		(named.call("Save") as Button).pressed.emit()
		await until(func() -> bool: return _stage.shell.editor_dialog == null, "saved and back", 20.0)
		var mine := func() -> Array:
			return _stage.core.object("library").get("workouts", []).filter(
				func(workout: Dictionary) -> bool: return workout.name == name_now)
		if not await until(func() -> bool: return not mine.call().is_empty(), "in the library", 20.0):
			return {}
		id = str(mine.call()[0].id)
		name_now += " again"
	await _act("delete_workout", {"id": id})
	return {}


func _do_settings(args: Dictionary) -> Dictionary:
	await _go("settings")
	for wanted: String in args.values:
		if await _tap(wanted):
			await get_tree().create_timer(2.0).timeout
	return {}


## A message to the coach, and the answer to what he proposes.
func _do_coach(args: Dictionary) -> Dictionary:
	await _go("home")
	var chat := _stage.shell.chat
	_stage.shell.toggle_coach(true)
	await until(func() -> bool: return chat.readiness() == "ready" and not chat.is_busy, "the coach is ready", 60.0)
	check(chat.ask(args.text), "the coach takes the message")
	await until(func() -> bool: return says(args.text), "sent", 20.0)
	var answered := ""
	if args.answer != "":
		if await until(func() -> bool: return _stage.find_text("Apply") != null and _stage.find_text("Decline") != null,
				"a proposal waits", 40.0):
			await _tap(args.answer)
			answered = args.answer
	await until(func() -> bool: return not chat.is_busy, "the answer is done", 60.0)
	_stage.shell.toggle_coach(false)
	await _stage.frames(5)
	return {"answered": answered}


func _differences() -> Array:
	return _stage.core.object("sync").get("differences", [])


func _do_connect(args: Dictionary) -> Dictionary:
	await _act("connect_intervals", {"athlete_id": "i7", "api_key": "made-up"})
	await _act("set_setting", {"key": "sync.calendar", "value": true})
	await _act("set_setting", {"key": "sync.rides", "value": "always"})
	return {}


## The calendar is compared with the stand-in's; what differs is chosen and settled.
func _do_sync(args: Dictionary) -> Dictionary:
	await _go("home")
	await _act("sync_now")
	# Until the interface has heard that a comparison is under way.
	await get_tree().create_timer(3.0).timeout
	var sync := func() -> Dictionary: return _stage.core.object("sync")
	await until(func() -> bool: return not sync.call().get("is_busy", true), "compared", 90.0)
	if not args.expect:
		return {"differences": _differences().size()}
	if not await until(func() -> bool: return not _differences().is_empty(), "a difference is raised", 30.0):
		return {}
	var found := _differences().size()
	_stage.shell.open_differences()
	await _stage.frames(10)
	for difference: Dictionary in _differences():
		var key := "differences %s %s" % [difference.id, args.side]
		var button := button_of(key)
		if button == null or button.disabled:
			key = "differences %s %s" % [difference.id, "here" if args.side == "there" else "there"]
			button = button_of(key)
		if button and not button.disabled:
			button.pressed.emit()
			await _stage.frames(5)
	await _tap("differences settle")
	await until(func() -> bool: return _differences().size() < found and not sync.call().get("is_busy", true),
		"settled", 90.0)
	var close := button_of("differences close")
	if close:
		close.pressed.emit()
	await _stage.frames(5)
	return {"differences": found, "left": _differences().size()}


## What the interface holds of these areas, for comparing with a fresh host.
func _do_states(args: Dictionary) -> Dictionary:
	await _go("home")
	await get_tree().create_timer(5.0).timeout
	var states := {}
	for area: String in args.areas:
		states[area] = _stage.core.state(area).get(area)
	return {"states": states}
