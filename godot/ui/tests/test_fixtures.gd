extends TestCase
## The mock-up fixtures have the shapes of the core's golden examples, so that a
## screen that works on them works on the real states.


## Every key of every object in `ours` is one the golden object has at that place.
func _keys(ours: Variant, golden: Array, path: String) -> void:
	# One of several shapes, of which the golden examples show some.
	if path.ends_with(".publication") or path.ends_with(".command"):
		return
	if ours is Dictionary:
		var known := {}
		for example in golden:
			if example is Dictionary:
				for key in example:
					if not known.has(key):
						known[key] = []
					known[key].append(example[key])
		if known.is_empty():
			return
		for key in ours:
			if known.has(key):
				_keys(ours[key], known[key], path + "." + key)
			elif not (path.ends_with(".value") or path.ends_with(".annotations") or path.ends_with(".form")):
				check(false, "%s.%s is not in the golden example" % [path, key])
		# What the golden example always has, ours must have too.
		for key in known:
			if not ours.has(key) and known[key].size() == golden.size():
				check(false, "%s.%s is missing" % [path, key])
	elif ours is Array:
		var items := []
		for example in golden:
			if example is Array:
				items.append_array(example)
		for i in ours.size():
			_keys(ours[i], items, path + "[]")


func test_mockup_states_have_the_golden_shapes() -> void:
	var golden := Stage.Fixture.read("golden/states.json")
	var mockup := Stage.Fixture.read("mockup.json")
	var states: Dictionary = mockup.states.duplicate()
	states.ride_setup = {"ride": mockup.ride_setup}
	states.live_ride = {"ride": mockup.replay[0].live}
	states.review = {"open": mockup.reviews.values()[0]}
	states.strava_post = {"post": mockup.strava_post}
	# A road of a world and one of the rider's own, as the fixture core shows them.
	for world: Dictionary in mockup.route_worlds:
		for route: Dictionary in world.routes:
			if route.preview != null and states.get("chosen_route") == null:
				states.chosen_route = {"route": {"world_id": world.id, "route_id": route.id, "title": route.name,
					"about_text": "", "picture_path": null, "preview": route.preview, "problem_text": null}}
	for area in states:
		var examples := []
		for key in golden:
			if key.begins_with(area + ", "):
				var content: Variant = golden[key].state[area]
				if content is Dictionary and not content.values().all(func(v: Variant) -> bool: return v == null):
					examples.append(content)
		if states[area] is Dictionary and not examples.is_empty():
			_keys(states[area], examples, area)
		checks += 1


func test_every_screen_draws_the_golden_states() -> void:
	for phase in ["empty", "before the ride", "after the ride", "in the ride"]:
		var stage := await open(Vector2i(1440, 900), "golden:" + phase)
		for screen in ["home", "calendar", "start", "rider", "workouts"]:
			stage.shell.go(screen)
			await stage.frames()
			check(stage.shell.screen.get_child_count() > 0, "%s with %s" % [screen, phase])
			check(not stage.texts().contains("<null>"), "%s with %s shows a null" % [screen, phase])
			if phase == "after the ride":
				_shows_what_is_there(stage, screen)


## The screen shows the states it was given, not merely something.
func _shows_what_is_there(stage: Stage, screen: String) -> void:
	var texts := stage.texts()
	match screen:
		"calendar":
			var wanted := PackedStringArray()
			for week in stage.fixture.object_of("calendar").weeks:
				for day in week.days:
					for card in day.cards:
						wanted.append(str(card.title))
			var shown := PackedStringArray()
			for card in stage.shell.find_children("*", "BaseButton", true, false):
				if card is SessionCard:
					shown.append(str((card as SessionCard).card.title))
			wanted.sort()
			shown.sort()
			equal(shown, wanted, "the calendar has a card for every session and ride of its weeks")
		"rider":
			for figure in _figures(stage.fixture.object_of("rider")):
				check(texts.contains(Format.plain(figure)), "rider shows the figure %s" % figure)


## Every figure of the profile that has a value.
func _figures(value: Variant) -> Array:
	var found: Array = []
	if value is Dictionary:
		if value.has("field") and value.get("value") != null:
			found.append(value.value)
		for key in value:
			found.append_array(_figures(value[key]))
	elif value is Array:
		for item in value:
			found.append_array(_figures(item))
	return found
