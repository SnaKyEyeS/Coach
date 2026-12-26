extends Node
## The interface over the real core: a host with simulated devices on a data
## directory of its own. It goes through the screens by the buttons a rider would
## press, rides, saves, and takes a picture of each step. Run by `real-core.sh`.

const Client := preload("res://core/core_client.gd")

var _out := ""
var _data := ""
var _stage: Stage
var _bad := 0


func _ready() -> void:
	var client := Client.new()
	for argument in OS.get_cmdline_user_args():
		if argument.begins_with("--data="):
			_data = argument.trim_prefix("--data=")
			client.data_directory = _data
		elif argument.begins_with("--runtime="):
			client.runtime_directory = argument.trim_prefix("--runtime=")
		elif argument.begins_with("--out="):
			_out = argument.trim_prefix("--out=")
	DirAccess.make_dir_recursive_absolute(_out)
	DirAccess.remove_absolute(_out.path_join("real-core.log"))
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", client)
	add_child(_stage)
	await _run()
	_log("DONE" if _bad == 0 else "%d step(s) failed" % _bad)
	get_tree().quit(0 if _bad == 0 else 1)


## To the terminal and to a file, so that a run that is cut off says how far it got.
func _log(line: String) -> void:
	line = "%4d s  %s" % [Time.get_ticks_msec() / 1000, line]
	print("real-core: " + line)
	var path := _out.path_join("real-core.log")
	var file := FileAccess.open(path, FileAccess.READ_WRITE if FileAccess.file_exists(path) else FileAccess.WRITE)
	file.seek_end()
	file.store_line(line)


func _run() -> void:
	if not await _until("the core is ready", func() -> bool: return _stage.core.status() == "ready"):
		return
	await _shot("home")
	await _coach()
	_stage.shell.go("home")
	await _stage.frames(5)
	_stage.shell.go("rider")
	await _shot("rider")
	await _rider_proposals()
	_stage.shell.go("home")
	await _stage.frames(5)
	await _appearance()
	await _popovers()
	_stage.shell.go("home")
	await _stage.frames(5)
	var ride := _stage.find_text("Ride", _stage.shell.screen) as BaseButton
	if not ride:
		_press("Ride")
		return
	ride.pressed.emit()
	await _until("the start screen", func() -> bool: return _stage.shell.screen_name == "start")
	if not await _until("Start can be pressed", func() -> bool:
			var button := _stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, 30.0):
		await _shot("start-blocked")
		return
	await _shot("start")
	_press("Start")
	if not await _until("the ride screen", func() -> bool: return _stage.shell.screen_name == "ride", 30.0):
		return
	_start_now()
	await _wait(12.0)
	await _shot("ride")
	_stage.key(KEY_SPACE)
	await _wait(1.5)
	await _shot("ride-paused")
	if not _press("End ride"):
		return
	await _stage.frames(5)
	if not _press("Save ride"):
		return
	await _until("the ride is saved", func() -> bool: return _stage.find_text("Ride saved") != null, 30.0)
	await _shot("ride-saved")
	await _until("the summary", func() -> bool: return _stage.find_text("Done") != null, 20.0)
	_press("Done")
	await _until("the calendar again", func() -> bool: return _stage.shell.screen_name == "home")
	await _shot("home-after")
	await _in_a_world()
	await _devices_and_settings()
	await _interrupted()


## The simulated devices are forgotten, found again and taken into use on the
## Devices screen; a setting is changed and holds over a restart of the host.
func _devices_and_settings() -> void:
	_stage.shell.go("devices")
	if not await _until("the devices", func() -> bool: return _says("Remembered") and _says("W")):
		return
	await _shot("devices")
	var core := _stage.core
	var remembered := func() -> Array: return core.object("devices").get("remembered", [])
	var addresses: Array = remembered.call().map(func(d: Dictionary) -> String: return str(d.address))
	for address in addresses:
		await _click_key("forget " + address)
	await _until("all forgotten", func() -> bool: return remembered.call().is_empty())
	# A search under way does not tell of them again: a new one does.
	var searching := func() -> bool: return core.object("devices").get("search") == "searching"
	if searching.call():
		await _click_key("search")
	await _until("the search stopped", func() -> bool: return not searching.call() and _says("Search again"))
	await _click_key("search")
	await _until("found again", func() -> bool:
		return core.object("devices").get("nearby", []).size() >= addresses.size(), 30.0)
	await _shot("devices-found")
	for address in addresses:
		await _click_key("use " + address)
	await _until("connected again, each with its use", func() -> bool:
		var uses: Array = remembered.call().map(func(d: Dictionary) -> String:
			return "%s %s" % [d.used_as, d.connection])
		uses.sort()
		return uses == ["heart_rate connected", "power connected", "trainer connected"], 40.0)
	await _shot("devices-again")

	_stage.shell.go("settings")
	await _until("the settings", func() -> bool: return _says("WHERE YOUR DATA IS") and (_says("MB") or _says("kB")), 20.0)
	await _click_key("coach.freedom=sessions")
	await _until("changed", func() -> bool: return _setting("coach.freedom") == "sessions")
	await _shot("settings")
	var lock: Variant = JSON.parse_string(FileAccess.get_file_as_string(_data.path_join("host.lock")))
	OS.kill(int(lock.pid))
	await _until("the host gone", func() -> bool: return core.status() != "ready", 20.0)
	await _until("another host", func() -> bool: return core.status() == "ready", 40.0)
	await _until("the setting held", func() -> bool:
		return _setting("coach.freedom") == "sessions" and _says("Sessions of the calendar"))
	await _click_key("coach.freedom=nothing")
	await _until("put back", func() -> bool: return _setting("coach.freedom") == "nothing")


## A click where the button with this focus key is drawn.
func _click_key(focus_key: String) -> void:
	for node in _stage.shell.find_children("*", "BaseButton", true, false):
		if str(node.get_meta("focus_key", "")) == focus_key and node.is_visible_in_tree():
			var holder: Node = node.get_parent()
			while holder and not holder is ScrollContainer:
				holder = holder.get_parent()
			if holder:
				(holder as ScrollContainer).ensure_control_visible(node)
				await _stage.frames(3)
			_stage.click(node.get_global_rect().get_center())
			await _stage.frames(5)
			return
	_bad += 1
	_log("no button %s. The screen says:\n%s" % [focus_key, _stage.texts()])


## Accept, undo and decline on the rider page, with what the demo data proposes.
func _rider_proposals() -> void:
	if _stage.find_text("Accept") == null:
		_log("the data holds no proposal about the profile: not tried")
		return
	_press("Accept")
	if await _until("applied, with Undo", func() -> bool: return _stage.find_text("Undo") != null):
		await _shot("rider-applied")
		_press("Undo")
		await _until("undone", func() -> bool: return _stage.find_text("Undo") == null)
	if _stage.find_text("Decline") != null:
		_press("Decline")
		await _until("declined", func() -> bool: return _stage.find_text("Decline") == null)


## Zoom by the keys and the theme by its setting, as the core keeps them.
func _appearance() -> void:
	var shell := _stage.shell
	_stage.key(KEY_PLUS, true)
	await _until("zoomed in", func() -> bool: return shell.zoom_percent() == 110 and is_equal_approx(_stage.zoom, 1.1))
	await _shot("zoom-110")
	_stage.key(KEY_0, true)
	await _until("zoom reset", func() -> bool: return shell.zoom_percent() == 100)
	shell.forced_theme = ""
	for theme in ["light", "dark"]:
		await _stage.core.act("set_setting", {"key": "interface.theme", "value": theme})
		await _until("the %s theme" % theme, func() -> bool: return Tokens.dark == (theme == "dark"))
		await _shot("theme-" + theme)


func _popovers() -> void:
	var cards := func(ridden: bool) -> Array:
		return _stage.shell.find_children("*", "BaseButton", true, false).filter(
			func(n: Node) -> bool: return n is SessionCard and ((n as SessionCard).card.get("ride") != null) == ridden)
	cards.call(true)[-1].pressed.emit()
	if await _until("the ride in the popover", func() -> bool: return _stage.find_text("Ask the coach about this ride") != null):
		await _shot("popover")
		var prepare := _stage.find_text("Prepare for Strava") as Button
		if not prepare or prepare.disabled:
			_log("publishing is not available, and the popover says why: %s" % _says("Strava"))
		else:
			_press("Prepare for Strava")
			await _until("the post", func() -> bool: return _says("Ready for Strava"))
			await _shot("strava-post")
	_stage.key(KEY_ESCAPE)
	await _stage.frames(5)
	if cards.call(false).is_empty():
		_log("no planned card")
		_bad += 1
		return
	var session := str(cards.call(false)[-1].card.session)
	var card_of := func() -> Array:
		return cards.call(false).filter(func(n: SessionCard) -> bool: return str(n.card.session) == session)
	card_of.call()[0].pressed.emit()
	await _stage.frames(5)
	await _shot("planned")
	_press("Skip")
	await _until("skipped", func() -> bool: return card_of.call()[0].card.status == "skipped")
	card_of.call()[0].pressed.emit()
	await _stage.frames(5)
	_press("Restore")
	await _until("restored", func() -> bool: return card_of.call()[0].card.status != "skipped")
	var date: String = card_of.call()[0].get_parent().get_parent().get_meta("date")
	card_of.call()[0].pressed.emit()
	await _stage.frames(5)
	_press("Move")
	await _stage.frames(5)
	(_stage.shell.popover.find_child("Days", true, false).get_child(1) as Button).pressed.emit()
	await _until("moved", func() -> bool:
		return not card_of.call().is_empty() and card_of.call()[0].get_parent().get_parent().get_meta("date") != date)


## A free ride in a world, chosen on the screen before the ride.
func _in_a_world() -> void:
	await _stage.core.act("choose", {"ride": "free"})
	_stage.shell.go("start")
	if not await _until("the worlds to choose from", func() -> bool: return _stage.find_text("The Larch Climb") != null, 30.0):
		return
	_press("The Larch Climb")
	await _stage.frames(10)
	await _shot("start-world")
	if not await _until("Start can be pressed", func() -> bool:
			var button := _stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, 30.0):
		return
	_press("Start")
	if not await _until("the world is built", func() -> bool:
			return _stage.shell.world != null and _stage.shell.world.is_settled(), 120.0):
		return
	_start_now()
	await _wait(12.0)
	var view: Node = _stage.shell.world.get_child(0) if _stage.shell.world.get_child_count() else null
	var live: Dictionary = _stage.core.object("live_ride").get("ride", {})
	_log("the core says %s m at %s m/s; the world is at %s m" % [live.get("distance_m"),
		live.get("speed_mps"), view.get("ride_position") if view else "no view"])
	await _shot("world-ride")
	_stage.key(KEY_SPACE)
	await _wait(1.5)
	await _shot("world-paused")
	_press("End ride")
	await _stage.frames(5)
	_press("Save ride")
	await _until("saved", func() -> bool: return _says("Ride saved"), 30.0)
	if _stage.shell.world != null:
		_log("the world was not released")
		_bad += 1
	await _shot("world-saved")
	await _until("the summary", func() -> bool: return _stage.find_text("Done") != null, 20.0)
	_press("Done")
	await _until("the calendar", func() -> bool: return _stage.shell.screen_name == "home")


## The host is killed in the middle of a ride: the next one finds it. Three
## times, for the three things that can be done with what is left.
func _interrupted() -> void:
	# A made-up account, taken up by the host that comes next, and only where
	# nothing can leave this computer: rides are then asked about.
	var account := OS.get_environment("COACH_ISOLATED") == "1"
	if account:
		var file := FileAccess.open(_data.path_join("intervals-icu.json"), FileAccess.WRITE)
		file.store_string(JSON.stringify({"athlete_id": "i1", "api_key": "made-up"}))
		file.close()
	else:
		_log("not isolated from the network: the upload question is not tried")

	# Discarded: nothing is added to the calendar.
	var before := await _ridden()
	if not await _break_off():
		return
	_press("Discard ride")
	await _stage.frames(5)
	await _shot("recover-discard")
	_press("Discard ride")
	await _until("discarded", func() -> bool: return _stage.shell.screen_name == "home" and not _says("did not finish"))
	if await _ridden() != before:
		_log("a discarded ride is in the calendar")
		_bad += 1

	# Saved as it is: it is in the calendar, and can be sent from there.
	if not await _break_off():
		return
	_press("Save ride")
	await _until("saved as it is", func() -> bool:
		return _stage.shell.screen_name == "home" and _cards(true).size() == before + 1, 30.0)
	await _shot("recover-saved")
	if account:
		await _upload_from_popover()

	if not await _break_off():
		return
	_press("Carry on where it stopped")
	if await _until("riding again", func() -> bool: return _stage.shell.screen_name == "ride", 30.0):
		await _wait(5.0)
		await _shot("carried-on")
		# It may wait paused already; else Space pauses it.
		if _stage.find_text("End ride") == null:
			_stage.key(KEY_SPACE)
			await _wait(1.0)
		_press("End ride")
		await _stage.frames(5)
		_press("Save ride")
		await _until("saved", func() -> bool: return _says("Ride saved"), 30.0)
		if account and await _until("the question after the ride", func() -> bool: return _stage.find_text("Not this one") != null):
			await _shot("saved-question")
			_press("Not this one")
			await _until("declined", func() -> bool: return _stage.find_text("Send it") == null)
			await _shot("saved-declined")
		await _until("the summary", func() -> bool: return _stage.find_text("Done") != null, 20.0)
		_press("Done")
		await _until("the calendar", func() -> bool: return _stage.shell.screen_name == "home")


## Starts a free ride, lets it run and kills the host under it.
func _break_off() -> bool:
	await _stage.core.act("choose", {"ride": "free"})
	_stage.shell.go("start")
	if not await _until("Start can be pressed", func() -> bool:
			var button := _stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, 30.0):
		return false
	_press("Start")
	if not await _until("the ride screen", func() -> bool: return _stage.shell.screen_name == "ride", 30.0):
		return false
	_start_now()
	await _wait(8.0)
	# Our own host, which says its number in the lock of our data.
	var lock: Variant = JSON.parse_string(FileAccess.get_file_as_string(_data.path_join("host.lock")))
	if not lock is Dictionary or not lock.has("pid"):
		_log("no number of the host in its lock")
		_bad += 1
		return false
	OS.kill(int(lock.pid))
	if not await _until("the interrupted ride", func() -> bool: return _says("did not finish"), 40.0):
		return false
	await _shot("recover")
	return true


## How many rides the calendar shows.
func _ridden() -> int:
	_stage.shell.go("home")
	await _stage.frames(5)
	return _cards(true).size()


func _cards(ridden: bool) -> Array:
	return _stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and ((n as SessionCard).card.get("ride") != null) == ridden)


## The ride saved last is sent from its popover; without a network it waits.
func _upload_from_popover() -> void:
	_cards(true)[-1].pressed.emit()
	if not await _until("the popover asks", func() -> bool: return _stage.find_text("Send it") != null):
		_stage.key(KEY_ESCAPE)
		return
	await _shot("popover-question")
	_press("Send it")
	await _until("it waits to be sent", func() -> bool: return _stage.find_text("Send it") == null)
	await _wait(3.0)
	await _shot("popover-waiting")
	_stage.key(KEY_ESCAPE)
	await _stage.frames(5)


## The chat over the host, with `fake_claude` answering.
func _coach() -> void:
	var chat := _stage.shell.chat
	if not _press("How was last week?"):
		return
	await _until("the coach is ready", func() -> bool: return chat.readiness() == "ready")
	await _shot("coach-open")
	await _asked("fake:hello", "a greeting")
	await _until("the greeting", func() -> bool: return not chat.is_busy and _says("Hello."))
	# A proposal waits: applied, then undone.
	await _asked("Add an easy day, please. fake:propose", "a proposal")
	if not await _until("the proposal waits", func() -> bool: return _says("PROPOSED CHANGES")):
		return
	await _shot("coach-waiting")
	if await _until("the details are offered", func() -> bool: return _stage.find_text("See what it changes") != null):
		_press("See what it changes")
		await _stage.frames(5)
		await _shot("coach-preview")
	_press("Apply")
	await _until("the answer after Apply", func() -> bool: return not chat.is_busy)
	await _shot("coach-applied")
	_press("Undo")
	await _until("undone", func() -> bool: return _says("Undone"))
	await _shot("coach-undone")
	# Declined.
	await _asked("And again? fake:propose", "another proposal")
	if await _until("the second waits", func() -> bool: return _stage.find_text("Decline") != null):
		_press("Decline")
		await _until("declined", func() -> bool: return not chat.is_busy and _says("Declined."))
	# Stopped by the rider.
	await _asked("Think long. fake:wait", "a long answer")
	await _until("it has begun", func() -> bool: return _says("Let me think"))
	_press("Stop")
	await _until("stopped", func() -> bool: return not chat.is_busy and _says("You stopped"))
	await _shot("coach-stopped")
	# With the freedom to change sessions: done at once.
	await _stage.core.act("set_setting", {"key": "coach.freedom", "value": "sessions"})
	await _asked("Once more. fake:propose", "a free change")
	await _until("done by the coach", func() -> bool: return not chat.is_busy and _says("Done by your coach."))
	await _shot("coach-freely")
	_press("Undo")
	await _until("the free change undone", func() -> bool: return _count("Undone") == 2)
	# The next is taken back from the card of the home screen.
	await _asked("Another one. fake:propose", "a second free change")
	await _until("done again", func() -> bool: return not chat.is_busy and _says("Done by your coach."))
	_press("×")
	if await _until("the home card says so", func() -> bool: return _says("Changed without asking")):
		await _shot("home-changed")
		_press("Undo")
		await _until("taken back", func() -> bool: return not _says("Changed without asking"))
	_press("How was last week?")
	await _stage.core.act("set_setting", {"key": "coach.freedom", "value": "nothing"})
	# Signed out, and in again.
	var marker := OS.get_environment("HOME").path_join("fake-logged-out")
	FileAccess.open(marker, FileAccess.WRITE).close()
	_press("×")
	await _stage.frames(5)
	_press("How was last week?")
	await _until("signed out is said", func() -> bool: return _says("not signed in"))
	await _shot("coach-signed-out")
	# The stand-in's sign-in: given up once, then finished with its code.
	_press("Sign in")
	await _until("the sign-in page", func() -> bool: return _says("claude.example/oauth"))
	await _shot("coach-signing-in")
	_press("Cancel")
	await _until("cancelled", func() -> bool: return _says("You cancelled"))
	_press("Sign in")
	await _until("the page again", func() -> bool: return _says("claude.example/oauth"))
	chat.code_draft = "right-code"
	chat.send_code()
	await _until("signed in", func() -> bool: return chat.readiness() == "ready" and _says("You are signed in"), 30.0)
	await _shot("coach-signed-in")
	# The restart the panel would send reaches the host, which has nothing to do.
	_stage.core.restart("chat")
	await _wait(1.0)
	if _stage.core.status() != "ready" or FileAccess.get_file_as_string(_data.path_join("host.log")).contains("refused"):
		_log("the host did not take the restart")
		_bad += 1
	FileAccess.open(marker, FileAccess.WRITE).close()
	_press("×")
	await _stage.frames(5)
	_press("How was last week?")
	await _until("signed out again", func() -> bool: return _says("not signed in"))
	DirAccess.remove_absolute(marker)
	# The panel has looked by itself when it opened; wait for the button to be back.
	await _until("Check again, or signed in already", func() -> bool:
		return chat.readiness() == "ready" or _stage.find_text("Check again") != null)
	if chat.readiness() != "ready":
		_press("Check again")
	await _until("signed in again", func() -> bool: return chat.readiness() == "ready")
	await _failures()
	_press("×")
	await _stage.frames(5)


## Every failure of the coach that is not the sign-in one: what is said and what
## is offered. The stalled one takes three minutes of silence and is left out.
func _failures() -> void:
	var chat := _stage.shell.chat
	var cases := [["fake:busy", "service", "Send again"], ["fake:limit", "usage_limit", "Send again"],
		["fake:die", "stopped", "Send again"], ["fake:no-tools", "no_tools", "Send again"],
		["fake:no-plan", "no_plan", "plan and billing"], ["fake:shell", "not_isolated", "a fault of the app"],
		["fake:no-model", "no_model", "Haiku"]]
	for case in cases:
		await _asked("Try this. " + case[0], case[0])
		var said := func() -> bool:
			return (not chat.is_busy and not chat.turns.is_empty()
				and chat.turns[-1].get("kind", "") == case[1] and _says(case[2]))
		if not await _until("%s is said" % case[1], said):
			continue
		await _shot("coach-failed-" + str(case[1]))
		if _count("Send again") > 1:
			_log("an old failure still offers to send again")
			_bad += 1
	var haiku := _buttons("Haiku")
	if haiku:
		haiku[0].pressed.emit()
		await _until("the model chosen", func() -> bool:
			return _setting("coach.model") == "haiku")
		await _stage.core.act("set_setting", {"key": "coach.model", "value": "sonnet"})
	# Without the program at all.
	var program := OS.get_environment("COACH_FAKE")
	DirAccess.rename_absolute(program, program + ".away")
	_press("×")
	await _stage.frames(5)
	_press("How was last week?")
	await _until("not installed is said", func() -> bool: return _says("not installed"))
	await _shot("coach-not_installed")
	DirAccess.rename_absolute(program + ".away", program)
	await _until("Check again can be pressed", func() -> bool: return _stage.find_text("Check again") != null)
	_press("Check again")
	await _until("found again", func() -> bool: return chat.readiness() == "ready")


func _buttons(starting: String) -> Array:
	return _stage.shell.find_children("*", "Button", true, false).filter(
		func(b: Button) -> bool: return b.text.begins_with(starting) and b.is_visible_in_tree())


func _setting(key: String) -> String:
	for item in _stage.core.object("settings").get("items", []):
		if str(item.key) == key:
			return str(item.value)
	return ""


func _asked(text: String, what: String) -> void:
	_stage.shell.chat.ask(text)
	await _until(what + " is sent", func() -> bool: return _says(text))


func _says(text: String) -> bool:
	return _stage.texts().contains(text)


func _count(text: String) -> int:
	return _stage.texts().count(text)


## A ride may wait for the rider, or have begun with his pedalling already.
func _start_now() -> void:
	if _stage.find_text("Start now") != null:
		_press("Start now")


func _press(text: String) -> bool:
	var pressed := _stage.press(text)
	if not pressed:
		_bad += 1
		_log("no button “%s”. The screen says:\n%s" % [text, _stage.texts()])
	return pressed


func _wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout


func _until(what: String, done: Callable, limit := 15.0) -> bool:
	var end := Time.get_ticks_msec() + int(limit * 1000)
	while not done.call():
		if Time.get_ticks_msec() > end:
			_bad += 1
			_log("waited in vain: %s. The screen says:\n%s" % [what, _stage.texts()])
			return false
		await get_tree().process_frame
	await _stage.frames(5)
	return true


func _shot(name_: String) -> void:
	_log("picture " + name_)
	await _stage.frames(5)
	# Also when the window is covered and the desktop asks for no frames.
	RenderingServer.force_draw(false)
	_stage.get_texture().get_image().save_png(_out.path_join(name_ + ".png"))
