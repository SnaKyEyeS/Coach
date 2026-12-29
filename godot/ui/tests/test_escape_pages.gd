extends TestCase
## Escape with nothing open: a page that shows a way back to its parent goes
## there, every other page stays. What the page asks, or what is carried, is
## taken back first.


func _escape(stage: Stage) -> void:
	stage.key(KEY_ESCAPE)
	await stage.frames(6)


func _go(stage: Stage, to: String, args := {}) -> void:
	stage.shell.go(to, args)
	await stage.frames(8)


func _button(stage: Stage, key: String) -> Button:
	for node: Button in stage.shell.screen.find_children("*", "Button", true, false):
		if str(node.get_meta("focus_key", "")) == key and node.is_visible_in_tree():
			return node
	return null


## The bar's pages, those its entry "Settings" leads to by their titles, and the
## home page.
func test_a_page_with_no_way_back_stays() -> void:
	var stage := await open()
	for page: String in ["home", "calendar", "plans", "workouts"] + SettingsPage.ids():
		await _go(stage, page)
		equal(stage.shell.screen_name, page, "there")
		var shown := stage.shell.screen
		await _escape(stage)
		await _escape(stage)
		equal(stage.shell.screen_name, page, "Escape leaves %s where it is" % page)
		equal(stage.shell.screen, shown, page + " is not made anew")


## The pages of "Ride" show "‹ Home", and Escape does what it does.
func test_the_pages_before_a_ride_go_where_their_back_button_does() -> void:
	for choice: Variant in [null, "free", "race", {"ftp_test": "ramp"}]:
		var stage := await open()
		if choice != null:
			stage.core.act("choose", {"ride": choice})
		await _go(stage, "start")
		check(stage.find_text("‹ Home", stage.shell.screen) != null, "%s: a way back is shown" % [choice])
		await _escape(stage)
		equal(stage.shell.screen_name, "home", "%s: Escape goes there" % [choice])
		close()


func test_a_plan_and_its_grid_go_back_to_their_parents() -> void:
	var stage := await open()
	await _go(stage, "plans")
	var plan: Dictionary = stage.fixture.object_of("plan").plans[0]
	await _go(stage, "plan_grid", {"open": str(plan.id)})
	await _escape(stage)
	equal(stage.shell.screen_name, "plan", "the grid's Done")
	await _escape(stage)
	equal(stage.shell.screen_name, "plans", "the plan's way back")
	await _escape(stage)
	equal(stage.shell.screen_name, "plans", "and no further")


func test_a_device_s_question_and_its_new_name_are_taken_back() -> void:
	# The fixture's core has no device and no question: a recorded host's devices,
	# one of whose offers is to be confirmed.
	var recorded := ReplayCore.new("home")
	close()
	_stage = Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark", recorded)
	add_child(_stage)
	await _stage.frames(4)
	var devices: Dictionary = _stage.core.object("devices").duplicate(true)
	for offer: Dictionary in devices.remembered[0].offers:
		if offer.action == "forget":
			offer.confirm_text = "Forget it?"
	var stage := await open()
	stage.fixture.set_area("devices", devices)
	await _go(stage, "devices")
	var asks: Button = null
	var key := ""
	for device in CoreTypes.devices(stage.core).remembered:
		for offer in device.offers:
			if asks == null and offer.confirm_text != null and offer.refused_text == null:
				key = OfferBar.key_of(offer, device.address)
				asks = _button(stage, key)
	check(asks != null, "an offer that asks first")
	if not asks:
		return
	var count := stage.fixture.sent.size()
	asks.pressed.emit()
	await stage.frames(5)
	check(_button(stage, "yes " + key) != null, "asked")
	await _escape(stage)
	check(_button(stage, "yes " + key) == null, "taken back")
	check(_button(stage, key) != null, "the offer is there again")
	equal(stage.shell.screen_name, "devices", "on the page")
	equal(stage.fixture.sent.slice(count), [], "nothing sent")
	var address: String = CoreTypes.devices(stage.core).remembered[0].address
	_button(stage, "rename " + address).pressed.emit()
	await stage.frames(8)
	check(_button(stage, "no name " + address) != null, "a name is asked for")
	# The first leaves the field.
	await _escape(stage)
	await _escape(stage)
	check(_button(stage, "no name " + address) == null, "the field is gone")
	equal(stage.shell.screen_name, "devices", "still on the page")
	equal(stage.fixture.sent.slice(count), [], "nothing sent")


func test_the_question_about_an_interrupted_ride_is_taken_back() -> void:
	var stage := await open()
	stage.fixture.interrupt()
	await stage.frames(8)
	var cancels := func() -> Array:
		return stage.shell.screen.find_children("*", "Button", true, false).filter(
			func(node: Node) -> bool: return str(node.get_meta("focus_key", "")).begins_with("no "))
	check(stage.press("Discard ride"), "discard")
	await stage.frames(5)
	equal(cancels.call().size(), 1, "asked")
	await _escape(stage)
	equal(cancels.call().size(), 0, "taken back")
	equal(stage.shell.screen_name, "recover", "on the page")


## What is carried is put down where it was, and the page under it stays.
func test_a_drag_is_given_up_and_the_grid_stays() -> void:
	var window := Vector2i(1280, 720)
	var stage := await open(window, "mockup", "ready", "light")
	var plan: Dictionary = stage.fixture.object_of("plan").plans[0]
	await _go(stage, "plan_grid", {"open": str(plan.id)})
	var strip := stage.shell.screen.find_child("Strip", true, false)
	var row := strip.find_children("Workout *", "", true, false)[0] as Control
	var cell := stage.shell.screen.find_children("Day *", "Control", true, false)[-1] as Control
	var count := stage.fixture.sent.size()
	await carry(stage, row, middle_of(cell))
	check(stage.gui_is_dragging(), "carried")
	await _escape(stage)
	check(not stage.gui_is_dragging(), "given up")
	equal(stage.shell.screen_name, "plan_grid", "still in the grid")
	await let_go(stage, middle_of(cell))
	equal(stage.fixture.sent.slice(count), [], "nothing moved")
