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


## A ride that can be started, whatever the recording refuses.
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


## Plays the recorded ride on to the first moment at which he holds a wheel: only then
## does the core tell a power to hold.
static func holding(replay: ReplayCore) -> void:
	var is_held := replay.play_until(func(core: ReplayCore) -> bool:
		var ride: Variant = core.state("live_ride").get("live_ride", {}).get("ride")
		if ride == null or ride.get("race") == null or ride.race.wheel == null:
			return false
		return ride.race.wheel.hold_power_w != null)
	assert(is_held, "the recorded race has no moment at which he holds a wheel")


## Changes `live_ride.ride` in place with `change` and tells it.
static func edit_live(replay: ReplayCore, change: Callable) -> void:
	var state := _of(replay, "live_ride")
	change.call(state.ride)
	replay.set_area("live_ride", state)



## Names for riders that the recording of a ride does not have.
const MORE_NAMES := ["Lena", "Milo", "Nora", "Otto", "Pia", "Quin", "Rosa", "Sam", "Tess", "Ugo"]


## The recorded ride of a race with `bots` riders beside him: each further one is
## put behind the last, in a pair, under a made-up name.
static func ride_riders(replay: ReplayCore, bots: int) -> void:
	var told := _of(replay, "ride_race")
	var field := _of(replay, "race_field")
	var riders: Array = told.race.riders
	var first := riders.size()
	var back := INF
	for rider: Dictionary in field.riders:
		back = minf(back, rider.along_m)
	for i in range(first, bots + 1):
		var id := "b%d" % i
		riders.append({"id": id, "name": MORE_NAMES[(i - first) % MORE_NAMES.size()], "is_me": false,
			"style": "sprinter", "style_text": "Sprinter", "colour": i})
		field.riders.append({"id": id, "along_m": back - 2.2 * ((i - first) / 2 + 1),
			"aside_m": -0.7 if i % 2 == 0 else 0.8, "speed_mps": field.riders[0].speed_mps, "power_w": 150,
			"rank": i + 1})
	replay.set_area("ride_race", told)
	replay.set_area("race_field", field)
	edit_live(replay, func(live: Dictionary) -> void:
		live.race.rider_count = bots + 1
		live.race.rider_count_text = "of %d" % (bots + 1)
		live.race.standing_word_text = "of %d" % (bots + 1)
		for group: Dictionary in live.race.groups:
			if group.has_me:
				group.size = bots + 1
				group.name = "You and %d" % bots)


## The recorded ride of a race before its start: on the grid, two abreast, with
## nothing having happened.
static func lined_up(replay: ReplayCore) -> void:
	var field := _of(replay, "race_field")
	for i in field.riders.size():
		var rider: Dictionary = field.riders[i]
		rider.merge({"along_m": 24.0 - int(i / 2.0) * 3.0, "aside_m": -0.6 if i % 2 == 0 else 0.7,
			"speed_mps": 0.0, "power_w": 0}, true)
	replay.set_area("race_field", field)
	var setup := _of(replay, "ride_setup")
	setup.ride.offers = [{"action": "start", "label": "Start now", "command": {"act": {"action": "start"}},
		"refused_text": null, "confirm_text": null, "about_text": null, "is_advised": false,
		"is_chosen": false}] + setup.ride.offers.filter(func(o: Dictionary) -> bool: return o.action == "discard")
	# Nothing to give up yet: the core asks what it asks in any ride.
	setup.ride.end_question = {"title": "End the ride?", "explanation": "Saving keeps what you have ridden."}
	replay.set_area("ride_setup", setup)
	edit_live(replay, func(live: Dictionary) -> void:
		live.merge({"progress": "ready", "power_3s_w": 0, "power_zone": null, "needle": null,
			"cadence_rpm": 0, "speed_number_text": "0.0", "speed_mps": 0.0,
			"elapsed": {"s": 0.0, "text": "0:00"}, "standstill": {"title": "Start pedalling",
				"explanation": "The race starts with your first strokes.",
				"text": "Start pedalling. The race starts with your first strokes."}}, true)
		live.road.merge({"lap_distance_m": 9.0}, true)
		var mine: Array = live.race.groups.filter(func(g: Dictionary) -> bool: return g.has_me)
		live.race.merge({"wheel": null, "name_tags": [], "change": null, "news": null,
			"standing_number_text": str(int(live.race.rider_count)), "standing_word_text": "riders",
			"left_text": "5.0 km to go", "left_number_text": "5.0", "left_word_text": "km to go",
			"place_m": 9.0, "groups": mine}, true))


## The recorded ride of a race while the field rolls out, `left_m` before the
## start: no groups, no gaps, nothing that has happened. With `waits`, everybody
## stands behind the car for him. The words are those a real core says.
static func rolling_out(replay: ReplayCore, left_m := 320, waits := false) -> void:
	edit_live(replay, func(live: Dictionary) -> void:
		var far := left_m >= 1000
		live.race.merge({"roll_out": {"left_m": float(left_m), "title_text": "Neutral start",
				"left_number_text": "%.1f" % (left_m / 1000.0) if far else str(left_m),
				"left_word_text": "km to the start" if far else "m to the start", "waits": waits,
				"waits_text": "The field waits for you" if waits else null},
			"notice": null, "left_mark": null, "lap_text": "Neutral start", "groups": [], "change": null, "news": null,
			"standing_number_text": str(int(live.race.rider_count)), "standing_word_text": "riders",
			"left_text": "5.0 km to go", "left_number_text": "5.0", "left_word_text": "km to go"}, true))


## The same behind the lead car: the car with its rear `ahead_m` of his front
## wheel, and how he is to its pace, `state` "field_waits", "on_pace" or "held".
static func behind_the_car(replay: ReplayCore, state := "on_pace", value := 0.5, ahead_m := 6.0) -> void:
	rolling_out(replay, 320, state == "field_waits")
	edit_live(replay, func(live: Dictionary) -> void:
		var words := {"field_waits": "The field waits for you", "held": "Held behind the car"}
		live.race.car = {"ahead_m": ahead_m, "rear_m": float(live.race.place_m) + ahead_m, "aside_m": 0.0,
			"length_m": 4.7, "speed_mps": 8.0, "is_leaving": false}
		live.race.pace = {"value": value, "on_pace_from": 0.3, "on_pace_to": 0.7, "state": state,
			"state_text": words.get(state)})


## The recorded ride of a race just after the flag, which is `age_s` seconds old.
static func flag_dropped(replay: ReplayCore, age_s := 1.0) -> void:
	edit_live(replay, func(live: Dictionary) -> void:
		live.race.merge({"roll_out": null, "pace": null, "notice": {"kind": "flag", "text": "Racing", "age_s": age_s},
			"change": null, "news": null}, true))


## The recorded ride of a race near its finish: `text` is the distance to go,
## `mark` what the core puts beside it ("" none, "last_kilometre", "finish"), and
## `notice` what it says across the card, as {kind, text}, or none. The words are
## those a real core says.
static func near_the_finish(replay: ReplayCore, text: String, mark := "", notice := {}) -> void:
	edit_live(replay, func(live: Dictionary) -> void:
		var told: Variant = null
		if not notice.is_empty():
			told = {"kind": notice.kind, "text": notice.text, "age_s": 1.0}
		live.race.merge({"left_text": text, "left_number_text": text.get_slice(" ", 0),
			"left_word_text": text.substr(text.find(" ") + 1), "left_mark": mark if mark else null,
			"notice": told, "change": null, "news": null}, true))


## The saved race with `bots` riders beside him: further ones stand before the
## last line, a second apart.
static func saved_riders(replay: ReplayCore, bots: int) -> void:
	_review(replay, func(ride: Dictionary) -> void:
		var result: Array = ride.race.race.result
		var first := result.size()
		var last: Dictionary = result.pop_back()
		for i in range(first, bots + 1):
			var line: Dictionary = result.back().duplicate(true)
			var gap: int = 3 + i - first
			line.merge({"rider_id": "b%d" % i, "name": MORE_NAMES[(i - first) % MORE_NAMES.size()],
				"is_me": false, "colour": i, "gap_s": float(gap), "gap_text": "+%d s" % gap,
				"result_text": "+%d s" % gap}, true)
			result.append(line)
		result.append(last)
		for i in result.size():
			result[i].rank = i + 1
			result[i].rank_number_text = str(i + 1)
		ride.race.rank = result.size()
		ride.race.placing_text = "%d%s of %d" % [result.size(), "st" if result.size() % 10 == 1 \
			and result.size() != 11 else "th", result.size()]
		ride.race.about_text = "Race, %d%s of %d" % [result.size(), "st" if result.size() % 10 == 1 \
			and result.size() != 11 else "th", result.size()]
		ride.race.setup_text = "%d riders at 90 to 105 %% of your FTP · 5.0 km" % bots)


## The saved race ended early, when the first `home` had finished and the rider
## had not.
static func ended_early(replay: ReplayCore, home: int) -> void:
	_review(replay, func(ride: Dictionary) -> void:
		var result: Array = ride.race.race.result
		var mine := 0
		for i in result.size():
			if result[i].is_me:
				mine = i
		var me: Dictionary = result.pop_at(mine)
		result.insert(maxi(home, 6), me)
		for i in result.size():
			result[i].rank = i + 1
			result[i].rank_number_text = str(i + 1)
			if i >= home:
				result[i].merge({"time": null, "gap_s": null, "gap_text": null,
					"unfinished_text": "Not finished", "clock_text": "Not finished",
					"result_text": "Not finished"}, true)
		ride.race.merge({"about_text": "Race, not finished", "placing_text": "Not finished",
			"is_finished": false, "rank": me.rank}, true))


## Changes the saved ride in both areas that tell it.
static func _review(replay: ReplayCore, change: Callable) -> void:
	for pair: Array in [["ride_review", "ride"], ["review", "open"]]:
		var state := _of(replay, pair[0])
		if state.get(pair[1]) != null:
			change.call(state[pair[1]])
			replay.set_area(pair[0], state)


## The rider and these, each [id, metres ahead of him, metres right of the
## middle, the core's words for how far ("" none)], the others gone.
static func placed(replay: ReplayCore, others: Array) -> void:
	var field := _of(replay, "race_field")
	var mine: Dictionary = field.riders.filter(func(r: Dictionary) -> bool: return r.id == "me")[0]
	var list: Array = [mine]
	mine.aside_m = 0.5
	for other: Array in others:
		list.append({"id": other[0], "along_m": mine.along_m + other[1], "aside_m": other[2],
			"speed_mps": mine.speed_mps, "power_w": 150, "rank": 2,
			"gap_m": null, "gap_text": other[3] if other.size() > 3 else null})
	# Gone first: they stand where told at once, and do not glide there.
	field.riders = []
	replay.set_area("race_field", field)
	field.riders = list
	replay.set_area("race_field", field)


## These riders named over their heads.
static func named(replay: ReplayCore, ids: Array) -> void:
	var names := {}
	for rider: Dictionary in _of(replay, "ride_race").race.riders:
		names[rider.id] = rider.name
	edit_live(replay, func(live: Dictionary) -> void:
		live.race.name_tags = ids.map(func(id: String) -> Dictionary:
			return {"rider_id": id, "name": names[id], "gap_m": null, "gap_text": null,
				"is_attacking": id == ids.back()}))


## The first `count` of the others are home: the result says them, and they are
## past the finish, ahead.
static func home(replay: ReplayCore, count: int) -> void:
	var told := _of(replay, "ride_race")
	var result: Array = []
	for i in count:
		var rider: Dictionary = told.race.riders[i + 1]
		result.append({"rider_id": rider.id, "name": rider.name, "is_me": false, "colour": rider.colour,
			"rank": i + 1, "rank_text": "%dth" % (i + 1), "rank_number_text": str(i + 1),
			"time": {"s": 500.0 + i, "text": "8:%02d" % (20 + i)}, "gap_s": null, "gap_text": null,
			"unfinished_text": null, "clock_text": "8:%02d" % (20 + i), "result_text": "8:%02d" % (20 + i)})
	told.race.result = result
	replay.set_area("ride_race", told)


## The names of the riders of the Race page, each made `length` characters long,
## with spaces or in one word.
static func long_names(replay: ReplayCore, length: int, spaced: bool) -> void:
	var state := _of(replay, "race_setup")
	var race: Dictionary = state.race
	var parts := "Maximiliane Vandenbrouck Oyelaran Castellanos " if spaced \
		else "MaximilianeVandenbrouckOyelaranCastellanos"
	var named_as := {}
	for i in race.bots.size():
		var long := ("%d" % i + parts.repeat(3)).left(length)
		named_as[race.bots[i].name] = long
		race.bots[i].name = long
	# What the core says with a name in it says the same one.
	for mark: Dictionary in race.marks:
		mark.label = named_as.get(mark.label, mark.label)
	for bot: Dictionary in race.bots:
		for attack: Dictionary in bot.attacks:
			for name_of: String in named_as:
				attack.strength_text = str(attack.strength_text).replace(name_of + "'s", named_as[name_of] + "'s")
	replay.set_area("race_setup", state)


## The saved race as ridden in a world.
static func ridden_in(replay: ReplayCore, world: String) -> void:
	_review(replay, func(ride: Dictionary) -> void:
		ride.annotations.world = world)
