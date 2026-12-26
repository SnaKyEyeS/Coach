extends RealCase
## A rider who has set nothing rides free: the real core's sentence on the ride,
## in the summary, and a card without a strip or a load.

const RideScreen := preload("res://ui/screens/ride/ride_screen.gd")
const SessionPopover := preload("res://ui/screens/home/session_popover.gd")


func _card() -> Dictionary:
	for week in _stage.core.object("calendar").get("weeks", []):
		for day in week.days:
			for card in day.cards:
				if card.get("ride") != null:
					return card
	return {}


func test_a_free_ride_on_an_empty_profile() -> void:
	var stage := await open_real("no_ftp")
	var core := stage.core
	await take_the_devices()
	await core.act("choose", {"ride": "free"})
	stage.shell.go("start")
	if not await until(func() -> bool:
			var button := stage.find_text("Start") as BaseButton
			return button != null and not button.disabled, "Start can be pressed without an FTP", 40.0):
		return
	stage.press("Start")
	if not await until(func() -> bool: return stage.shell.screen_name == "ride" and not live().is_empty(), "riding"):
		return
	if live().get("progress") == "ready":
		stage.press("Start now")
	if not await until(func() -> bool: return live().get("progress") == "riding", "the clock runs"):
		return
	await get_tree().create_timer(8.0).timeout
	var bar: ZoneBar = (stage.shell.screen as RideScreen).layout.get(&"zone_bar")
	check(bar.missing().contains("FTP"), "the sentence on the ride screen: " + bar.missing())
	equal(bar.segments(), [], "no bar")
	equal(live().get("zone_times"), [], "no time in zones")
	stage.key(KEY_SPACE)
	await until(func() -> bool: return says("End ride"), "paused")
	press("End ride")
	await stage.frames(5)
	press("Save ride")
	await until(func() -> bool: return says("Ride saved"), "saved")
	await until(func() -> bool: return stage.find_text("Done") != null, "the summary", 20.0)
	press("Done")
	if not await until(func() -> bool: return not _card().is_empty(), "the ride is in the calendar"):
		return
	var card := _card()
	equal(card.blocks, [], "a card without a strip")
	equal(card.numbers.get("load"), null, "and without a load")
	await core.act("open_ride", {"id": card.ride})
	if not await until(func() -> bool:
			var open: Variant = core.object("review").get("open")
			return open != null and open.id == card.ride, "the ride is opened"):
		return
	var body := SessionPopover.content(core.object("review"), str(card.ride))
	stage.shell.add_child(body)
	await stage.frames(3)
	var why := str(core.object("review").open.figures.get("no_ftp_text"))
	check(why.contains("FTP") and says(why), "the summary says why: " + why)
	check(not stage.texts().split("\n").has("Load"), "no load figure")
