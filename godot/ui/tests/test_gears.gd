extends TestCase
## Virtual gears in a ride: what is drawn, and the keys.

const GEARS := {"text": "50 × 17", "front": 50, "rear": 17, "index": 10, "count": 15, "mode": "synchro",
	"mode_text": "Synchro", "can_shift_up": true, "can_shift_down": true, "can_shift_front_up": false,
	"can_shift_front_down": true, "limit_text": null}
const GEAR_ACTIONS := ["shift", "shift_front", "set_shifting"]


## A ride held still on its first snapshot, with `changes` to the gear; with null
## the ride has none.
func _riding(changes: Variant = {}, world := false) -> Stage:
	var stage := await open()
	stage.fixture.start_ride(world)
	stage.fixture.hold()
	var gears: Variant = null
	if changes != null:
		gears = GEARS.merged(changes, true)
	stage.fixture.show_snapshot(0, {"gears": gears, "progress": "riding"})
	await stage.frames(8)
	stage.fixture.sent.clear()
	return stage


## The actions sent to the ride: the gears' or the others.
func _sent(stage: Stage, gear := true) -> Array:
	return stage.fixture.sent.filter(func(c: Dictionary) -> bool: return c.has("act")).map(
		func(c: Dictionary) -> Variant: return c.act.action).filter(
		func(a: Variant) -> bool: return (a is Dictionary and str(a.keys()[0]) in GEAR_ACTIONS) == gear)


func _vitals(stage: Stage) -> Control:
	var layout := stage.shell.screen.get(&"layout") as Control
	return layout.get(&"vitals")


func test_a_ride_without_gears_draws_none_and_keeps_its_keys() -> void:
	var stage := await _riding(null, true)
	check((_vitals(stage).get(&"gears") as Dictionary).is_empty(), "no gear")
	for code in [KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_G]:
		stage.key(code)
	await stage.frames(3)
	equal(_sent(stage), [], "nothing about gears")
	equal(_sent(stage, false).size(), 4, "the arrows are the intensity's")


func test_the_gear_is_drawn_from_the_state() -> void:
	var stage := await _riding({}, true)
	var vitals := _vitals(stage)
	var drawn: Dictionary = vitals.get(&"gears")
	equal([drawn.text, drawn.mode_text], ["50 × 17", "Synchro"], "the core's words")
	var tall: float = vitals.call(&"design_height")
	stage.fixture.show_snapshot(0, {"gears": GEARS.merged({"text": "50 × 15", "limit_text": "As hard as it gets."},
		true)})
	await stage.frames(3)
	equal((vitals.get(&"gears") as Dictionary).text, "50 × 15", "the next state's")
	check(float(vitals.call(&"design_height")) > tall, "room for the limit")


func test_each_key_sends_its_command_once() -> void:
	for case: Array in [[KEY_UP, {"shift": {"by": 1}}], [KEY_DOWN, {"shift": {"by": -1}}],
			[KEY_LEFT, {"shift_front": {"by": -1}}], [KEY_RIGHT, {"shift_front": {"by": 1}}],
			[KEY_G, {"set_shifting": {"mode": "synchro"}}]]:
		var stage := await _riding({"mode": "manual", "can_shift_front_up": true})
		stage.key(case[0])
		for i in 20:
			stage.key(case[0], false, true)
		await stage.frames(3)
		equal(_sent(stage), [case[1]], "%s held" % OS.get_keycode_string(case[0]))
		equal(_sent(stage, false), [], "and nothing else")
		close()


func test_g_goes_round_the_modes() -> void:
	for pair: Array in [["synchro", "automatic"], ["automatic", "manual"]]:
		var stage := await _riding({"mode": pair[0]})
		stage.key(KEY_G)
		await stage.frames(3)
		equal(_sent(stage), [{"set_shifting": {"mode": pair[1]}}], "after " + pair[0])
		close()


func test_the_chainring_is_the_rider_s_in_manual_only() -> void:
	var stage := await _riding({"can_shift_front_up": true})
	stage.key(KEY_LEFT)
	stage.key(KEY_RIGHT)
	await stage.frames(3)
	equal(_sent(stage), [], "not in synchro")


func test_what_cannot_be_done_sends_nothing() -> void:
	var stage := await _riding({"can_shift_up": false, "can_shift_down": false})
	stage.key(KEY_UP)
	stage.key(KEY_DOWN)
	await stage.frames(3)
	equal(_sent(stage), [], "at the end of the cassette")


func test_the_keys_are_told_where_the_ride_stands_still() -> void:
	var stage := await _riding({"mode": "manual"})
	stage.fixture.show_snapshot(0, {"gears": GEARS.merged({"mode": "manual"}, true), "progress": "paused"})
	await stage.frames(5)
	for words in ["↑ ↓  shift", "← →  chainring", "G  shifting mode"]:
		check(stage.texts().contains(words), words)
	check(not stage.texts().contains("intensity"), "the arrows are not the intensity's")


func test_the_core_s_own_example_is_drawn() -> void:
	var golden := Stage.Fixture.read("golden/states.json")
	var ride: Dictionary = golden["live_ride, in a world"].state.live_ride.ride
	var stage := await _riding({}, true)
	stage.fixture.set_area("live_ride", {"ride": ride})
	await stage.frames(5)
	equal((_vitals(stage).get(&"gears") as Dictionary).text, ride.gears.text, "its gear")
	stage.key(KEY_UP)
	await stage.frames(3)
	equal(_sent(stage), [{"shift": {"by": 1}}], "and its keys")
