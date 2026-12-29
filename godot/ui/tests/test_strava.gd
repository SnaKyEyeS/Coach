extends TestCase
## A ride made ready for Strava: asked for from a past ride and after one, shown
## as the core has it, and answered with the core's commands.

const StravaData := preload("res://ui/tests/strava_data.gd")

var _copied: Array[String] = []
var _opened: Array[String] = []


func _ready_stage(theme := "dark") -> Stage:
	_copied = []
	_opened = []
	var stage := await open(Vector2i(1440, 900), "mockup", "ready", theme)
	stage.shell.copy_text = func(text: String) -> void: _copied.append(text)
	stage.shell.open_outside = func(what: String) -> void: _opened.append(what)
	return stage


## The open ride's Strava row, as for a rider without a link.
func _unlinked(stage: Stage) -> void:
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	review.open.services = [StravaData.strava_cases(str(review.open.id))["no link"]]
	stage.fixture.set_area("review", review)
	await stage.frames(4)


func _past_ride(stage: Stage) -> void:
	stage.shell.go("calendar")
	await stage.frames(4)
	for card in stage.shell.find_children("*", "BaseButton", true, false):
		var session := card as SessionCard
		if session and session.card.get("ride") != null:
			session.pressed.emit()
			break
	await stage.frames(4)


func _names(stage: Stage) -> Array:
	return stage.fixture.sent.map(func(command: Dictionary) -> String: return command.keys()[0])


func _sent(stage: Stage, name_of: String) -> Array:
	return stage.fixture.sent.filter(func(command: Dictionary) -> bool: return command.has(name_of)) \
		.map(func(command: Dictionary) -> Variant: return command[name_of])


func _post(stage: Stage) -> Dictionary:
	var post: Variant = stage.fixture.object_of("strava_post").get("post")
	return post if post is Dictionary else {}


func test_a_past_ride_is_made_ready_and_shown() -> void:
	var stage := await _ready_stage()
	await _past_ride(stage)
	await _unlinked(stage)
	var ride: Dictionary = stage.fixture.object_of("review").open
	check(stage.press("Prepare…"), "offered on a past ride")
	await stage.frames(6)
	equal(_sent(stage, "prepare_strava_post"), [{"ride_id": str(ride.id)}], "the offer's command")
	var post := _post(stage)
	var view := stage.shell.popover.find_children("*", "VBoxContainer", true, false).filter(
		func(node: Node) -> bool: return node is StravaPostView)
	equal(view.size(), 1, "the pop-up is up")
	for words: String in [post.title, post.description, post.file_name, post.folder_path, post.notes[0],
			post.notes[1], str(ride.when_text), "It is on Strava", "Not published"]:
		check(stage.texts().contains(words), "it shows %s" % words)
	check(stage.shell.popover.find_child("Map", true, false) != null, "the map")
	check(stage.shell.popover.find_child("Profile", true, false) is RouteProfile, "the profile")
	(stage.shell.popover.find_child("CopyTitle", true, false) as Button).pressed.emit()
	(stage.shell.popover.find_child("CopyDescription", true, false) as Button).pressed.emit()
	equal(_copied, [post.title, post.description], "copied as the core has them")
	stage.press("Open folder")
	stage.press("Open Strava's upload page")
	equal(_opened, [post.folder_path, post.upload_url], "the folder and the page")


func test_what_is_said_afterwards_and_closing() -> void:
	var stage := await _ready_stage("light")
	await _past_ride(stage)
	await _unlinked(stage)
	var id := str(stage.fixture.object_of("review").open.id)
	stage.press("Prepare…")
	await stage.frames(6)
	var layer := stage.shell.popover
	check(stage.press("It is on Strava"), "it can be said")
	await stage.frames(6)
	equal(_sent(stage, "note_publication"), [{"ride_id": id, "is_published": true}], "noted")
	check(stage.shell.popover == layer, "the pop-up stays")
	equal((stage.find_text("It is on Strava") as Button).theme_type_variation, &"SegmentOn", "and shows it")
	check(not _names(stage).has("close_strava_post"), "not closed yet")
	stage.key(KEY_ESCAPE)
	await stage.frames(6)
	check(stage.shell.popover == null, "Escape closes it")
	equal(_names(stage).count("close_strava_post"), 1, "and the core is told, once")
	# A post that the core takes away goes without a word back.
	await _past_ride(stage)
	await _unlinked(stage)
	stage.press("Prepare…")
	await stage.frames(6)
	stage.fixture.set_area("strava_post", {"post": null})
	await stage.frames(6)
	check(stage.shell.popover == null, "gone with the post")
	equal(_names(stage).count("close_strava_post"), 1, "nothing to say")


func test_no_road_and_no_offer() -> void:
	var stage := await _ready_stage()
	await _past_ride(stage)
	var review: Dictionary = stage.fixture.object_of("review").duplicate(true)
	review.open.services = [StravaData.strava_cases(str(review.open.id))["from elsewhere"]]
	stage.fixture.set_area("review", review)
	await stage.frames(4)
	check(stage.find_text("Prepare…") == null, "nothing to prepare")
	check(stage.texts().contains("Recorded elsewhere"), "and why")
	var placeless: Dictionary = stage.fixture._strava_post(str(review.open.id))
	placeless.preview.map = []
	stage.fixture.set_area("strava_post", {"post": placeless})
	await stage.frames(6)
	check(stage.shell.popover.find_child("Map", true, false) == null, "no positions, no map")
	check(stage.shell.popover.find_child("Profile", true, false) != null, "the profile alone")
	var bare: Dictionary = stage.fixture._strava_post(str(review.open.id))
	bare.preview = null
	stage.fixture.set_area("strava_post", {"post": bare})
	await stage.frames(6)
	check(stage.texts().contains("Ready for Strava"), "shown")
	check(not stage.texts().contains("WHAT STRAVA GETS"), "with nothing to draw")


func test_prepared_from_a_ride_just_saved() -> void:
	var stage := await _ready_stage()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(4)
	stage.fixture.set_area("ride", {"over": {"ride": "new-ride", "directory": null, "title": "Ride saved",
		"problems": [], "nothing_kept": null, "trainer_warning": null}})
	await stage.frames(8)
	var said: Dictionary = stage.fixture.object_of("ride_review").duplicate(true)
	said.ride.services = [StravaData.strava_cases("new-ride")["no link"]]
	stage.fixture.set_area("ride_review", said)
	await stage.frames(6)
	check(not stage.texts().contains("Publish to Strava?"), "no question")
	check(stage.press("Prepare…"), "it can be made ready")
	await stage.frames(6)
	equal(_sent(stage, "prepare_strava_post"), [{"ride_id": "new-ride"}], "the offer's command")
	check(stage.texts().contains("Ready for Strava"), "the pop-up over the saved ride")
	stage.press("×")
	await stage.frames(6)
	check(stage.shell.popover == null, "closed")
