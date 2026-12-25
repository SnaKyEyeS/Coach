class_name RaceStates
## A race in states the recording (`recorded/race.jsonl`) does not hold, made
## from it, for the tests and the captures of the Race page: other laps and
## riders, a road that is no loop, the flat road, a device that is not ready.
## The figures of other laps are the recording's in proportion, and their time is
## still being estimated.
## Each takes a `ReplayCore` of the scene "race".


## The world's picture and map where this computer has them: the recording
## names them where the recording host had them.
static func local_files(replay: ReplayCore) -> void:
	var shown := _of(replay, "chosen_route")
	var route: Dictionary = shown.route
	var folder := ProjectSettings.globalize_path("res://world/worlds/%s/" % route.world_id)
	route.picture_path = folder + "picture.webp"
	var backdrop: Dictionary = route.preview.backdrop
	for side in ["dark_path", "light_path"]:
		backdrop[side] = folder + str(backdrop[side]).get_file()
	replay.set_area("chosen_route", shown)


## A ride that can be started, as it will be once races can.
static func can_start(replay: ReplayCore) -> void:
	var preparation := _of(replay, "preparation")
	preparation.missing = []
	preparation.start_offer.refused_text = null
	for offer: Dictionary in preparation.ride_offers:
		offer.refused_text = null
	replay.set_area("preparation", preparation)


## What the core says beside Start to a rider who has not given his weight.
static func weight_unknown(replay: ReplayCore) -> void:
	var preparation := _of(replay, "preparation")
	preparation.remarks = ["Your weight is not set: speed and distance are those of a rider of 70 kg."]
	replay.set_area("preparation", preparation)


static func setup(replay: ReplayCore) -> Dictionary:
	return _of(replay, "race_setup").race


## Changes `race_setup.race` in place with `change` and tells it.
static func edit(replay: ReplayCore, change: Callable) -> void:
	var state := _of(replay, "race_setup")
	change.call(state.race)
	replay.set_area("race_setup", state)


static func laps(replay: ReplayCore, count: int) -> void:
	edit(replay, func(race: Dictionary) -> void:
		var lap: float = race.length_m / race.laps.value
		var more: float = float(count) / race.laps.value
		for figure: Dictionary in race.figures:
			match figure.key:
				"distance":
					figure.value = lap * count
					figure.text = "%.1f km" % (figure.value / 1000.0)
				"climbing":
					figure.value *= more
					figure.text = "%d m" % roundi(figure.value)
				"climbs":
					figure.value *= more
					figure.text = str(roundi(figure.value))
				"time":
					figure.value = null
					figure.text = "estimating…"
		race.duration = null
		race.laps.value = count
		race.laps.value_text = "%d laps" % count
		race.length_m = lap * count
		race.end_text = "%.1f km" % (race.length_m / 1000.0)
		var marks: Array = race.marks.filter(func(mark: Dictionary) -> bool: return mark.kind != "lap")
		for i in range(1, count):
			marks.append({"id": "lap %d" % (i + 1), "at_m": lap * i, "at_text": "", "label": "Lap %d" % (i + 1),
				"kind": "lap", "is_movable": false})
		marks.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.at_m < b.at_m)
		race.marks = marks)


## So many riders, each further one a copy of one before under another name.
static func riders(replay: ReplayCore, count: int) -> void:
	edit(replay, func(race: Dictionary) -> void:
		var names := ["Lena", "Milo", "Nora", "Otto", "Pia", "Quin", "Rosa", "Sam", "Tess", "Ugo"]
		var bots: Array = race.bots
		var first := bots.size()
		for i in range(first, count):
			var bot: Dictionary = bots[i % first].duplicate(true)
			bot.name = names[(i - first) % names.size()]
			# The recording's ids are the core's; these say nothing either.
			bot.id = "made-%d" % i
			bot.attacks = []
			for offer: Dictionary in bot.offers + [bot.mass_as_you]:
				if offer.command != null:
					var arguments: Variant = offer.command.values()[0]
					arguments.bot_id = bot.id
			bots.append(bot)
		race.bots = bots.slice(0, count)
		race.bot_count.value = count
		race.bot_count.value_text = "%d riders" % count)


## The road of one of the rider's own routes, from its start to its finish.
static func one_way(replay: ReplayCore, route_id := "gpx-paterberg") -> void:
	var mockup: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/mockup.json"))
	var route: Dictionary = {}
	for one: Dictionary in mockup.route_worlds[0].routes:
		if one.id == route_id:
			route = one
	replay.set_area("chosen_route", {"route": {"world_id": null, "route_id": route_id, "title": route.name,
		"about_text": "Your route, without a world", "picture_path": null, "preview": route.preview,
		"problem_text": null}})
	_place(replay, route_id, route.name)
	edit(replay, func(race: Dictionary) -> void:
		race.is_loop = false
		race.laps = {"value": 1, "min": 1, "max": 1, "unit": "", "value_text": "Start to finish"}
		race.length_m = route.preview.length_m
		race.end_text = route.preview.length_text
		race.marks = [race.marks.back()]
		race.marks[0].at_m = 0.8 * race.length_m)


## The flat road: no preview, and a lap is 5 km.
static func flat(replay: ReplayCore) -> void:
	replay.set_area("chosen_route", {"route": {"world_id": null, "route_id": "flat", "title": "Flat road",
		"about_text": "A flat road, no scenery.", "picture_path": null, "preview": null, "problem_text": null}})
	_place(replay, "flat", "Flat road")
	edit(replay, func(race: Dictionary) -> void:
		race.length_m = 5000.0 * race.laps.value
		race.end_text = "%d km" % (5 * race.laps.value)
		var marks: Array = []
		for mark: Dictionary in race.marks:
			mark.at_m = mark.at_m * race.length_m / 22336.0
			marks.append(mark)
		race.marks = marks)


## A road whose file cannot be read: no laps, no places, no attacks. The words
## are a stand-in: the real ones are the core's.
static func unreadable(replay: ReplayCore) -> void:
	var words := "The file of this route cannot be read."
	replay.set_area("chosen_route", {"route": {"world_id": null, "route_id": "gone", "title": "Lost route",
		"about_text": "Your route, without a world", "picture_path": null, "preview": null,
		"problem_text": words}})
	_place(replay, "gone", "Lost route")
	edit(replay, func(race: Dictionary) -> void:
		race.laps = null
		race.length_m = null
		race.start_text = null
		race.end_text = null
		race.duration = null
		race.figures = []
		race.marks = []
		race.problem_text = words
		# No number while the road cannot be read, and no change by hand.
		race.attack_count = null
		race.attack_count_text = null
		for offer: Dictionary in race.offers:
			offer.refused_text = words
		for bot: Dictionary in race.bots:
			bot.attacks = []
			for offer: Dictionary in bot.offers + bot.styles + [bot.mass_as_you]:
				offer.refused_text = words)


static func device_away(replay: ReplayCore) -> void:
	var preparation := _of(replay, "preparation")
	var entry: Dictionary = preparation.devices[0]
	entry.connection = "searching"
	entry.readiness_text = "Not ready"
	entry.text = "The trainer is not in reach yet: pedal it awake."
	replay.set_area("preparation", preparation)


static func _place(replay: ReplayCore, route_id: String, name_of: String) -> void:
	var preparation := _of(replay, "preparation")
	preparation.chosen_place = {"world_id": null, "world_name": "No world", "route_id": route_id,
		"route_name": name_of}
	replay.set_area("preparation", preparation)


## The content of an area, to be changed and told again.
static func _of(replay: ReplayCore, area: String) -> Dictionary:
	return replay.state(area)[area]


## The recorded ride of a race, which was on the flat road, as if ridden in a
## world.
static func in_world(replay: ReplayCore, world := "holloway") -> void:
	var setup := _of(replay, "ride_setup")
	setup.ride.world = world
	replay.set_area("ride_setup", setup)


## Changes `live_ride.ride` in place with `change` and tells it.
static func edit_live(replay: ReplayCore, change: Callable) -> void:
	var state := _of(replay, "live_ride")
	change.call(state.ride)
	replay.set_area("live_ride", state)

