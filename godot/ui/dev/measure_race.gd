extends ReplayCore
## For measuring (`measure.gd`): a race under way that never ends. The field is
## INVENTED: no recording has 20 riders close ahead of him. `count` others ride
## two abreast from 3 m ahead of him, the heaviest case for the worlds
## (`tools/count_riders.gd`), all at one speed, told five times a second as the
## ride goes on. His figures are those of the recorded ride of a race, round and
## round; the riders, the group, the standing, the news and the names over two
## riders are made up.

const SPEED := 9.0  # m/s
const CADENCE := 90.0
const EVERY := 0.2  # s between tellings, as the fixture's ride

var _count := 0
var _lives: Array[Dictionary] = []
var _names: Array[String] = []
var _start := 0.0
var _time := 0.0
var _told := -1


## `world` is where it is ridden; "" for the road seen from above.
func _init(count: int, world := "") -> void:
	super("race_ride", 0)
	_count = count
	var at := 0
	while not _ahead.is_empty():
		at += 500
		play_to(at)
		var live: Dictionary = state("live_ride").live_ride.ride
		if live.progress == "riding" and not live.get("is_paused", false):
			_lives.append(live)
	_start = _lives[0].race.place_m
	if world:
		RaceStates.in_world(self, world)
	var told: Dictionary = state("ride_race").ride_race
	var recorded: Array = told.race.riders
	for i in range(1, recorded.size()):
		_names.append(recorded[i].name)
	_names.append_array(RaceStates.MORE_NAMES)
	var riders: Array = [recorded[0]]
	for i in range(1, count + 1):
		riders.append({"id": "b%d" % i, "name": _name(i), "is_me": false, "style": "steady",
			"style_text": "Steady", "colour": i})
	told.race.riders = riders
	told.race.riding_count = count + 1
	told.race.events = []
	set_area("ride_race", told)
	_tell()


func _process(delta: float) -> void:
	_time += delta
	if int(_time / EVERY) != _told:
		_tell()


func _name(i: int) -> String:
	return _names[(i - 1) % _names.size()]


func _tell() -> void:
	_told = int(_time / EVERY)
	var along := _start + SPEED * _time
	var field: Dictionary = state("race_field").race_field
	var riders: Array = [{"id": "me", "along_m": along, "aside_m": 0.5, "speed_mps": SPEED,
		"power_w": 180, "rank": _count + 1, "gap_m": null, "gap_text": null}]
	for i in _count:
		var gap := 3.0 + 2.2 * (i / 2)
		riders.append({"id": "b%d" % (i + 1), "along_m": along + gap, "aside_m": -0.5 if i % 2 == 0 else 0.5,
			"speed_mps": SPEED, "power_w": 180, "rank": _count - i, "gap_m": gap, "gap_text": "%.0f m" % gap})
	field.riders = riders
	set_area("race_field", field)

	var live: Dictionary = _lives[_told % _lives.size()].duplicate(true)
	live.merge({"distance_m": along, "speed_mps": SPEED, "cadence_rpm": CADENCE,
		"elapsed": {"s": 97.0 + _time, "text": "%d:%02d" % [int(97.0 + _time) / 60, int(97.0 + _time) % 60]}}, true)
	var group: Dictionary = live.race.groups[0]
	group.merge({"has_me": true, "size": _count + 1, "at_m": along, "gap_s": 0.0, "gap_text": null, "gap_number_text": null,
		"name": "You and %d" % _count if _count else "You"}, true)
	var tags: Array = []
	# The one ahead of him, whose wheel he follows, and one who attacks.
	for i: int in [1, 4]:
		if i <= _count:
			tags.append({"rider_id": "b%d" % i, "name": _name(i), "is_attacking": i == 4,
				"gap_m": 3.0 if i == 1 else null, "gap_text": "3.0 m" if i == 1 else null})
	var news: Variant = null
	if _count >= 4:
		news = {"age_s": 0.5, "deed_text": "attacks", "kind": "attack", "name": _name(4), "number": 0,
			"rider_id": "b4", "text": "%s attacks" % _name(4)}
	live.race.merge({"place_m": along, "groups": [group], "name_tags": tags, "news": news, "change": null,
		"wheel": null, "rank": _count + 1, "rank_text": _ordinal(_count + 1),
		"rider_count": _count + 1, "rider_count_text": "of %d" % (_count + 1),
		"standing_number_text": _ordinal(_count + 1), "standing_word_text": "of %d" % (_count + 1)}, true)
	set_area("live_ride", {"ride": live})


static func _ordinal(n: int) -> String:
	var suffix := "th"
	if n % 100 not in [11, 12, 13]:
		suffix = {1: "st", 2: "nd", 3: "rd"}.get(n % 10, "th")
	return "%d%s" % [n, suffix]
