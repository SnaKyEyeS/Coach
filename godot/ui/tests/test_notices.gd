extends TestCase
## The core's notices and failed commands reach the rider on every screen.

## What the review of the night's code found said only where nobody looks: the
## core's words (`launch.rs`, `ride/mod.rs`, `sync/mod.rs`, `app.rs`).
const UNPLUG := "The trainer may still hold the power of the interrupted ride, it could not be released: timed out. Unplug it for a moment."
const NOT_SAVED := "Not saved yet: offered again at the next start."
const AWAKE := "The computer cannot be kept awake (no logind): leave the lid open, and see that it does not go to sleep."
const NOT_SENT := "Nothing could be sent to intervals.icu: unauthorised"
const UNREAD := "the store could not be read"


func _notices(stage: Stage, list: Array) -> void:
	var notices: Array = []
	for i in list.size():
		notices.append({"id": i + 1, "at_unix_ms": 1000 + i, "is_urgent": list[i][1], "text": list[i][0]})
	stage.fixture.set_area("notices", {"notices": notices, "counted": list.size()})


## Puts away the last message that can be: one of the bar's while it has one.
func _put_away(stage: Stage) -> void:
	for under: Node in [stage.shell.status.message, stage.shell.notices]:
		var buttons := under.find_children("*", "Button", true, false).filter(
			func(one: Button) -> bool: return one.is_visible_in_tree() and not one.is_queued_for_deletion())
		if not buttons.is_empty():
			(buttons[-1] as Button).pressed.emit()
			return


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
			_put_away(stage)
			await stage.frames(3)
			seen += stage.texts()
		for other in [AWAKE, NOT_SENT, UNREAD]:
			check(seen.contains(other), "%s: %s" % [screen, other])


func test_urgent_ones_come_first_and_dismissing_one_tells_the_core() -> void:
	var stage := await open()
	_notices(stage, [[AWAKE, false], [UNPLUG, true]])
	await stage.frames(4)
	check(stage.find_text(UNPLUG).global_position.y < stage.find_text(AWAKE).global_position.y,
		"urgent above, though it came later")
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


func _page(stage: Stage) -> Rect2:
	return stage.shell.screen.get_global_rect()


## No message that passes moves anything: they are said in the bar at the foot,
## and what lies over the page takes none of its room.
func test_no_message_moves_the_page() -> void:
	for window: Array in [[Vector2i(1440, 900), 100], [Vector2i(1280, 900), 150], [Vector2i(1000, 900), 100]]:
		var stage := await open(window[0])
		stage.fixture.set_setting("interface.zoom", window[1])
		await stage.frames(6)
		var page := _page(stage)
		var bar := stage.shell.status.get_global_rect()
		var top := (stage.shell.get(&"_top") as Control).get_global_rect()
		var long := "The plan cannot be exported: ".repeat(8)
		var passing := {
			"preparing": func() -> void: stage.shell.say_preparing("The Old Forest (8 of 9)… 14 %"),
			"a failed command": func() -> void: stage.core.failed.emit(long),
			"a notice": func() -> void: _notices(stage, [[NOT_SENT, false], [AWAKE, false]]),
			"an urgent notice": func() -> void: _notices(stage, [[UNPLUG, true]]),
			"the connection": func() -> void: stage.fixture.set_status("lost"),
		}
		for what: String in passing:
			(passing[what] as Callable).call()
			await stage.frames(6)
			var of := "%s at %s, %d %%" % [what, window[0], window[1]]
			equal(_page(stage), page, "the page, with " + of)
			equal(stage.shell.status.get_global_rect(), bar, "the bar, with " + of)
			equal((stage.shell.get(&"_top") as Control).get_global_rect(), top, "the top bar, with " + of)


func test_a_message_in_the_bar_is_cut_and_whole_as_its_tooltip() -> void:
	var stage := await open(Vector2i(960, 900))
	var text := "Preparing a world with a very long name for its first ride ".repeat(4)
	stage.shell.say_preparing(text)
	await stage.frames(6)
	var line := stage.shell.status.message
	var words := line.find_children("*", "Label", true, false)[0] as Label
	equal([words.text, words.tooltip_text], [text, text], "whole in the tooltip")
	check(stage.shell.status.get_global_rect().encloses(line.get_global_rect()),
		"in the bar: %s in %s" % [line.get_global_rect(), stage.shell.status.get_global_rect()])
	stage.shell.say_preparing("")
	await stage.frames()
	check(not line.visible, "gone")


## Where there is no bar at the foot the line lies over the page.
func test_without_the_bar_a_message_lies_over_the_page() -> void:
	var stage := await open(Vector2i(1280, 500))
	check(not stage.shell.status.visible, "a low window has no bar")
	var page := _page(stage)
	stage.core.failed.emit("Refused.")
	await stage.frames(6)
	check(stage.shell.notices.visible and stage.texts().contains("Refused."), "said")
	equal(_page(stage), page, "and nothing moved")


## The line of a move is passing too: it stands in the top bar, and must not
## take a second line there.
func test_the_line_of_a_move_moves_nothing() -> void:
	for window: Array in [[Vector2i(1440, 900), 100], [Vector2i(1280, 900), 150], [Vector2i(1000, 900), 100],
			[Vector2i(1000, 900), 175]]:
		var stage := await open(window[0])
		stage.fixture.set_setting("interface.zoom", window[1])
		stage.shell.go("calendar")
		await stage.frames(8)
		var page := _page(stage)
		stage.shell.call("_say_moved", {"text": "Endurance with tempo moved to Saturday 26 December",
			"undo": {"label": "Undo", "command": {}}})
		await stage.frames(6)
		check(stage.texts().contains("moved to Saturday"), "said at %s, %d %%" % window)
		equal(_page(stage), page, "the page, with a move said at %s, %d %%" % window)


func test_a_message_in_the_bar_lies_between_its_ends_in_a_wide_window() -> void:
	var stage := await open(Vector2i(2560, 1440))
	stage.shell.go("calendar")
	await stage.frames(3)
	stage.core.failed.emit("The ride could not be sent.")
	await stage.frames(6)
	var line := stage.shell.status.message.get_global_rect()
	var devices := (stage.shell.status.get(&"_row") as Control).get_children()
	var last := (devices.back() as Control).get_global_rect().end.x
	var sync := (stage.shell.status.get(&"_sync") as Control).get_global_rect().position.x
	check(line.size.x > 0.0 and line.position.x >= last and line.end.x <= sync,
		"%s between %s and %s" % [line, last, sync])
