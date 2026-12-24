extends TestCase
## What is said when the core is not there, and that nothing old passes for live.

const GOES_ON := "Your ride goes on and is recorded."
const STOPPED := "Recording has stopped and the trainer may hold its last load: ease off."


func _riding() -> Stage:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(5)
	return stage


func _faded(stage: Stage) -> bool:
	return stage.shell.screen.layout.power.modulate.a < 1.0


func test_a_lost_socket_says_the_ride_goes_on() -> void:
	var stage := await _riding()
	stage.fixture.set_status("lost")
	await stage.frames(5)
	check(stage.texts().contains("Connection lost. " + GOES_ON + " Trying again…"), "said in words")
	check(_faded(stage), "old numbers are faded")
	stage.fixture.set_status("ready")
	await stage.frames(5)
	check(not stage.texts().contains(GOES_ON), "gone when back")
	check(not _faded(stage), "and fresh again")


func test_an_ended_core_is_not_said_to_record() -> void:
	var stage := await _riding()
	stage.fixture.set_status("ended")
	await stage.frames(5)
	var said := stage.texts()
	check(said.contains("The core has stopped. " + STOPPED + " Starting it again…"), "the truth: " + said)
	check(not said.contains("goes on"), "nothing about going on")
	check(_faded(stage), "old numbers are faded")


func test_a_silent_core_says_the_numbers_are_old() -> void:
	var stage := await _riding()
	stage.fixture.set_status("silent")
	await stage.frames(5)
	check(stage.texts().contains("does not answer"), "said")
	check(not stage.texts().contains("is recorded"), "and nothing is promised")
	check(_faded(stage), "faded")


func test_another_version_is_its_own_case() -> void:
	var stage := await _riding()
	stage.fixture.set_status("version_mismatch")
	await stage.frames(5)
	check(stage.texts().contains("different versions"), "said")
	check(not stage.texts().contains("goes on and is recorded"), "not the lost socket's words")


func test_after_the_core_died_the_interrupted_ride_is_offered_and_the_danger_stays_said() -> void:
	var stage := await _riding()
	stage.fixture.set_status("ended")
	await stage.frames(5)
	# The new core: no ride, and the one that stopped waits.
	stage.fixture.interrupt()
	stage.fixture.set_area("ride", "idle")
	stage.fixture.set_status("ready")
	await stage.frames(8)
	equal(stage.shell.screen_name, "recover", "straight to carrying on")
	check(stage.texts().contains("The core stopped during your ride"), "still said")
	check(stage.texts().contains("trainer may have held"), "with the trainer")


func test_devices_show_nothing_live_without_the_core() -> void:
	var stage := await open()
	stage.shell.go("devices")
	stage.fixture.show_devices("connected")
	await stage.frames(5)
	check(stage.texts().contains("172 W"), "a reading while connected")
	for status in ["lost", "ended", "silent"]:
		stage.fixture.set_status(status)
		await stage.frames(8)
		check(not stage.texts().contains("172 W"), status + ": no reading")
		check(not stage.texts().contains("· connected"), status + ": no connection claimed")
		var dots := stage.shell.find_children("*", "Control", true, false).filter(
			func(c: Node) -> bool: return c is DeviceStatus.Dot and not c.hollow and c.is_visible_in_tree())
		equal(dots.size(), 0, status + ": no full dot")
