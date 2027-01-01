extends TestCase
## A ride of a rider without an FTP: the core's sentence stands where the zone
## bar and the load would be, and nothing is drawn empty, as 0 or as a dash.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const SessionPopover := preload("res://ui/components/session_popover.gd")
const WHY := "FTP not set: no zones or load. Set it on the Rider page."
const JUDGED := "FTP was not set for this ride: no zones or load."


func _free_ride(window: Vector2i, world: bool) -> Stage:
	var stage := await open(window)
	var mockup := Stage.Fixture.read("mockup.json")
	var setup: Dictionary = mockup.ride_setup.duplicate(true)
	setup.merge({"kind": "free", "title": "Free ride", "ftp_w": null, "no_ftp_text": WHY, "planned": null,
		"strip": [], "steps": [], "zone_bar": [], "world": "larch_climb" if world else null}, true)
	var live: Dictionary = mockup.replay[0].live.duplicate(true)
	live.merge({"zone_times": [], "power_zone": null, "target_zone": null, "needle": null, "target_mark": null,
		"target_w": null, "adherence": null, "adherence_text": null, "step": null, "step_name": null,
		"step_target": null, "step_left": null, "next_name": null, "next_target": null, "remaining": null,
		"strip_position": 0.0}, true)
	stage.fixture.hold()
	stage.fixture.set_area("ride_setup", {"ride": setup})
	stage.fixture.set_area("live_ride", {"ride": live})
	stage.fixture.set_area("ride", "riding")
	await stage.frames(6)
	return stage


func _says_why(stage: Stage, where: String) -> void:
	var bar: ZoneBar = (stage.shell.screen as RideScreen).layout.get(&"zone_bar")
	equal(bar.missing(), WHY, where + ": the sentence in the bar's place")
	check(bar.is_visible_in_tree() and bar.size.x > 0.0, where + ": it has room")
	check(bar.missing_height() <= bar.size.y, "%s: it fits: %s of %s" % [where, bar.missing_height(), bar.size.y])
	equal(bar.segments(), [], where + ": no bar")
	bar.toggle()
	check(not bar.by_time, where + ": nothing to switch to")
	equal(bar.mouse_default_cursor_shape, Control.CURSOR_ARROW, where + ": no hand over a sentence")


func test_the_plain_ride_screen_says_why_there_is_no_zone_bar() -> void:
	for window: Vector2i in [Vector2i(1440, 900), Vector2i(960, 600)]:
		_says_why(await _free_ride(window, false), str(window))


func test_over_a_world_it_is_said_in_the_power_card() -> void:
	var stage := await _free_ride(Vector2i(1920, 1080), true)
	var view: Control = (stage.shell.screen as RideScreen).layout
	var power: Control = view.get(&"power")
	var bar: ZoneBar = view.get(&"zone_bar")
	equal(bar.missing(), WHY, "the sentence")
	equal(bar.zones, [] as Array[ZoneBar.Zone], "no bar")
	equal(power.get(&"target"), "", "no target")


func test_with_an_ftp_the_bar_is_drawn() -> void:
	var stage := await open()
	stage.fixture.start_ride(false)
	stage.fixture.hold()
	await stage.frames(5)
	var bar: ZoneBar = (stage.shell.screen as RideScreen).layout.get(&"zone_bar")
	equal(bar.missing(), "", "no sentence")
	check(not bar.segments().is_empty(), "the bar")


func test_the_summary_says_why_instead_of_a_load() -> void:
	var stage := await open()
	var ride: Dictionary = Stage.Fixture.read("mockup.json").reviews.values()[0].duplicate(true)
	ride.figures.merge({"ftp_w": null, "no_ftp_text": JUDGED, "load": null, "intensity": null,
		"intensity_text": null}, true)
	ride.efforts = []
	# As the core lists them: what there is none of is not among them.
	ride.figure_list = ride.figure_list.filter(
		func(line: Dictionary) -> bool: return not line.key in ["load", "intensity"])
	var body := SessionPopover.content({"open": ride}, str(ride.id))
	stage.shell.add_child(body)
	await stage.frames(3)
	var said := stage.texts()
	check(said.contains(JUDGED), "the sentence")
	check(not said.split("\n").has("Load"), "no load figure")
	check(not said.split("\n").has("Intensity"), "no intensity")


func test_a_calendar_card_without_a_strip_keeps_no_room_for_one() -> void:
	var stage := await open()
	stage.shell.go("calendar")
	await stage.frames(4)
	var cards := stage.shell.find_children("*", "BaseButton", true, false).filter(
		func(n: Node) -> bool: return n is SessionCard and (n as SessionCard).card.get("ride") != null)
	var data: Dictionary = cards[0].card.duplicate(true)
	var with_strip := SessionCard.new(data)
	data = data.duplicate(true)
	data.blocks = []
	data.load_label = null
	var without := SessionCard.new(data)
	for card: SessionCard in [with_strip, without]:
		stage.shell.add_child(card)
		card.size.x = 140.0
	await stage.frames(3)
	var lost: float = with_strip.get_combined_minimum_size().y - without.get_combined_minimum_size().y
	# The strip and the gap under it; without the load the figures may also take a row less.
	check(lost >= 33.0, "no room kept for a strip: %s" % lost)
	check(not str(without._metrics).contains("Load"), "no load")
