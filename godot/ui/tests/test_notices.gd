extends TestCase
## The core's notices and failed commands reach the rider on every screen.

## What the review of the night's code found said only where nobody looks: the
## core's words (`launch.rs`, `ride/mod.rs`, `sync/mod.rs`, `app.rs`).
const UNPLUG := "The trainer may still hold the power of the interrupted ride, it could not be released: timed out. Unplug it for a moment."
const NOT_SAVED := "The ride could not be saved now: it is found when the app starts again."
const AWAKE := "The computer cannot be kept awake (no logind): leave the lid open, and see that it does not go to sleep."
const NOT_SENT := "Nothing could be sent to intervals.icu: unauthorised"
const UNREAD := "the store could not be read"


func _notices(stage: Stage, list: Array) -> void:
	var notices: Array = []
	for i in list.size():
		notices.append({"id": i + 1, "at_unix_ms": 1000 + i, "is_urgent": list[i][1], "text": list[i][0]})
	stage.fixture.set_area("notices", {"notices": notices, "counted": list.size()})


func _all() -> Array:
	return [[UNPLUG, true], [NOT_SAVED, true], [AWAKE, false], [NOT_SENT, false], [UNREAD, false]]


func test_every_notice_reaches_every_screen() -> void:
	for screen in ["home", "start", "rider", "devices", "settings", "ride"]:
		var stage := await open()
		if screen == "ride":
			stage.fixture.start_ride(false)
			stage.fixture.hold()
		else:
			stage.shell.go(screen)
		await stage.frames(4)
		_notices(stage, _all())
		await stage.frames(4)
		var said := stage.texts()
		for urgent in [UNPLUG, NOT_SAVED]:
			check(said.contains(urgent), "%s: %s" % [screen, urgent])
		# The others give way one to another, and each comes.
		var seen := said
		for i in 3:
			var buttons := stage.shell.notices.find_children("*", "Button", true, false)
			(buttons[-1] as Button).pressed.emit()
			await stage.frames(3)
			seen += stage.texts()
		for other in [AWAKE, NOT_SENT, UNREAD]:
			check(seen.contains(other), "%s: %s" % [screen, other])


func test_urgent_ones_come_first_and_dismissing_one_tells_the_core() -> void:
	var stage := await open()
	_notices(stage, [[AWAKE, false], [UNPLUG, true]])
	await stage.frames(4)
	var said := stage.texts()
	check(said.find(UNPLUG) < said.find(AWAKE), "urgent above, though it came later")
	var buttons := stage.shell.notices.find_children("*", "Button", true, false)
	(buttons[0] as Button).pressed.emit()
	await stage.frames(3)
	equal(stage.fixture.sent[-1], {"dismiss_notice": {"id": 2}}, "told")
	check(not stage.texts().contains(UNPLUG), "gone")
	check(stage.texts().contains(AWAKE), "the other stays")


func test_an_urgent_notice_is_not_left_behind_a_popover() -> void:
	var stage := await open()
	stage.shell.open_popover(Popover.new(Control.new()))
	_notices(stage, [[UNPLUG, true]])
	await stage.frames(4)
	check(stage.shell.popover == null, "closed")


func test_a_failed_command_is_said_during_a_ride() -> void:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(4)
	stage.fixture.fail_with = "There is no step before this one."
	stage.key(KEY_SPACE)
	await stage.frames(5)
	check(stage.texts().contains("There is no step before this one."), "said over the ride")
