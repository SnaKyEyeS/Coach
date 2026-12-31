extends RealCase
## A ride made ready for Strava by a real core, without a link: from the summary
## once it is saved, and seen from the calendar afterwards. Nothing is opened or sent anywhere.


func _post() -> Dictionary:
	var post: Variant = _stage.core.object("strava_post").get("post")
	return post if post is Dictionary else {}


func _ride() -> Dictionary:
	var open: Variant = _stage.core.object("review").get("open")
	return open if open is Dictionary else {}


func _chosen() -> String:
	for offer: Dictionary in _post().get("offers", []):
		if offer.is_chosen:
			return str(offer.label)
	return ""


func test_after_a_ride_and_from_the_calendar() -> void:
	var stage := await open_real("strava")
	var copied: Array[String] = []
	stage.shell.copy_text = func(text: String) -> void: copied.append(text)
	stage.shell.open_outside = func(_what: String) -> void: pass
	await take_the_devices()
	if not await ride_freely():
		return
	await get_tree().create_timer(12.0).timeout
	stage.key(KEY_SPACE)
	await until(func() -> bool: return button_of("go_on") != null, "paused", 10.0)
	press("End ride")
	await stage.frames(3)
	press("save")
	if not await until(func() -> bool: return stage.find_text("Prepare…") != null, "offered once it is saved", 30.0):
		return
	# Still there after the screen has settled.
	await get_tree().create_timer(2.0).timeout
	check(says("Not linked") and not says("Publish to Strava?"), "a row, and no question")
	var id := str(_ride().id)
	press("Prepare…")
	if not await until(func() -> bool: return says("Ready for Strava"), "the post", 20.0):
		return
	var post := _post()
	print("      title: %s\n      description: %s\n      file: %s" % [post.title, post.description, post.file_path])
	check(str(post.file_path).begins_with(data), "the file is in the test's own folder")
	check(FileAccess.file_exists(post.file_path), "and there")
	check(says(str(post.title)) and says(str(post.file_name)), "shown")
	(stage.shell.popover.find_child("CopyDescription", true, false) as Button).pressed.emit()
	equal(copied, [post.description], "copied")
	press("It is on Strava")
	await until(func() -> bool: return _chosen() == "It is on Strava", "noted", 10.0)
	await until(func() -> bool: return str(_ride().get("publication_state")) == "published", "on the ride too", 10.0)
	stage.key(KEY_ESCAPE)
	await until(func() -> bool: return _post().is_empty(), "closed at the core", 10.0)
	# The ride's own file, for the import below.
	var file := str(post.file_path)
	await stage.frames(5)
	await until(func() -> bool: return stage.find_text("Done") != null, "the summary", 20.0)
	press("Done")
	if not await until(func() -> bool: return stage.shell.screen_name == "home", "the home page", 20.0):
		return
	check(says("FITNESS"), "with the fitness card")
	stage.shell.go("calendar")
	await stage.frames(10)
	var cards := func() -> Array:
		return stage.shell.find_children("*", "BaseButton", true, false).filter(func(node: Node) -> bool:
			return node is SessionCard and str((node as SessionCard).card.get("ride")) == id)
	if not await until(func() -> bool: return not cards.call().is_empty(), "the ride's card", 10.0):
		return
	cards.call()[0].pressed.emit()
	# By hand and without a link: it is said to be there, and can be made ready again.
	if not await until(func() -> bool: return stage.find_text("Prepare…") != null, "offered again", 20.0):
		return
	check(says("Sent"), "and where it stands")
	press("Prepare…")
	await until(func() -> bool: return says("Ready for Strava"), "the post again", 20.0)
	equal(_chosen(), "It is on Strava", "as he said")
	# The ride's own file, a workout and something else, imported together.
	stage.shell.close_popover()
	var zwo := data.path_join("short.zwo")
	FileAccess.open(zwo, FileAccess.WRITE).store_string("<workout_file><name>Short one</name><sportType>bike</sportType>"
		+ "<workout><SteadyState Duration=\"300\" Power=\"0.6\"/></workout></workout_file>")
	var notes := data.path_join("notes.txt")
	FileAccess.open(notes, FileAccess.WRITE).store_string("not a workout")
	stage.shell.go("workouts")
	await stage.frames(5)
	stage.shell.screen.call("import_files", PackedStringArray([file, zwo, notes]))
	if not await until(func() -> bool: return not stage.shell.imports.is_running(), "all three done", 20.0):
		return
	await stage.frames(5)
	for line: String in stage.shell.imports.said_all():
		print("      " + line)
	print("      " + "\n      ".join(stage.shell.imports.refused))
	check(says("Imported 1 of 3 files: 1 workout."), "the new one is counted")
	check(says("1 ride was there already."), "the ride is known")
	check(says("1 file was refused:") and says("notes.txt"), "and the other one said")
