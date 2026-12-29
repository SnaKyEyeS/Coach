extends RefCounted
## What the generated fixtures hold of Strava and of a ride's rows
## (`make_fixtures.py`), and how a stage is given it.


static func _data() -> Dictionary:
	return Stage.Fixture.read("mockup.json")


## The area `strava`: "not linked", "denied", "signing in", "linked", "ended" or
## "refused".
static func account(named: String) -> Dictionary:
	return _data().strava_states.accounts[named]


## Puts the account on the stage, with the card's settings as they are for it.
static func give(stage: Stage, named: String) -> void:
	var states: Dictionary = _data().strava_states
	var all: Dictionary = stage.fixture.object_of("settings").duplicate(true)
	all.items = all.items.filter(func(item: Dictionary) -> bool: return item.group != "strava")
	all.items.append_array(states.settings["linked" if named in ["linked", "ended", "refused"] else "not linked"])
	stage.fixture.set_area("settings", all)
	stage.fixture.set_area("strava", states.accounts[named])


## Every row of intervals.icu, by case.
static func intervals_cases() -> Dictionary:
	return _data().row_cases.intervals_icu


## Every row of Strava, by case.
static func strava_cases() -> Dictionary:
	return _data().row_cases.strava


## The row of the ride as kept here: "saved" or "no file".
static func local(named := "saved") -> Dictionary:
	return _data().row_cases.local[named]
