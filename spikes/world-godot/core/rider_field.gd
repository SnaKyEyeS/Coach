class_name RiderField
extends RefCounted
## Where the riders of a race are between two tellings, and what their legs do:
## numbers only, nothing drawn. The application tells the field five times a
## second (or less well); `advance` glides every rider on from his speed and
## place, so that nothing jumps.
##
## `along` is metres since the route's start with every lap counted, so there is
## no seam in it; `aside` is metres right of the middle of the road, as the
## application's road has it (`lateral` is where that is on a world's narrower
## one).

const SELF := "me"  ## the rider himself, among those told
## A telling this old is run on at its speed in full; over the next FADE
## seconds the riders come to rest.
const HOLD := 0.5
const FADE := 1.0
const CATCH_TIME := 0.4  ## s, in which a small error is mostly made good
const CATCH := 5.0  ## m/s, the most that is added or taken to make good an error
const JUMP := 30.0  ## m: farther off than this is another place, not an error
const SIDEWAYS := 1.2  ## m/s
const PLAIN := 1.0  ## m from the middle: to here the world's road is as the application's
const SQUEEZE := 0.3  ## and beyond it, so much of a metre is drawn for a metre

const SLOW_TIME := 20.0  ## s, of the power a sprint stands out from
## A sprint: so much above his usual power, and worth getting up for.
const SPRINT_TIMES := 1.6
const SPRINT_MORE := 80.0
const SPRINT_LEAST := 250.0
const SPRINT_ALWAYS := 550.0
const SPRINT_HELD := 1.5  ## s, at least

const COASTING_W := 10.0


class Ride:
	var id := ""
	var colour := -1
	var along := 0.0  ## shown
	var aside := 0.0
	var speed := 0.0  ## m/s, of what is shown
	var told_along := 0.0
	var told_aside := 0.0
	var told_speed := 0.0
	var power := NAN
	var told_cadence := -1.0
	var age := 0.0  ## s since the last telling
	var usual := NAN  ## W, slowly
	var sprint_for := 0.0  ## s the sprint has lasted; 0: none
	## His own, so that legs do not turn in step.
	var beat := 0.0  ## rev/min above or below the others'

	## rev/min for the legs on a road of this gradient: what was told, else
	## guessed from the power; below 0 unknown.
	func cadence(grade: float) -> float:
		if told_cadence >= 0.0:
			return told_cadence
		if is_nan(power):
			return -1.0
		if power < RiderField.COASTING_W or speed < 0.3:
			return 0.0
		if sprinting():
			return 106.0 + beat
		# Slower up the steep, where some get out of the saddle and some do not.
		return lerpf(86.0, 71.0, clampf((grade - 0.03) / 0.07, 0.0, 1.0)) + beat

	func sprinting() -> bool:
		return sprint_for > 0.0


var riders := {}  ## id -> Ride


## The latest telling: {id, along_m, aside_m, speed_mps} and, if known,
## power_w, cadence and colour, per rider. Whoever is missing is gone; an empty
## list ends the field.
func tell(list: Array) -> void:
	var seen := {}
	for entry: Dictionary in list:
		var id := str(entry.get("id", ""))
		if id == "" or not entry.has("along_m"):
			continue
		var ride: Ride = riders.get(id)
		var new := ride == null
		if new:
			ride = Ride.new()
			ride.id = id
			ride.beat = float(RiderLooks.pick(id, "beat", 15)) - 7.0
			riders[id] = ride
		ride.told_along = float(entry.along_m)
		ride.told_aside = float(entry.get("aside_m", 0.0))
		ride.told_speed = clampf(float(entry.get("speed_mps", 0.0)), 0.0, 30.0)
		var power: Variant = entry.get("power_w")
		ride.power = NAN if power == null else float(power)
		var cadence: Variant = entry.get("cadence")
		ride.told_cadence = -1.0 if cadence == null else float(cadence)
		var colour: Variant = entry.get("colour")
		if colour != null:
			ride.colour = int(colour)
		ride.age = 0.0
		if new:
			_put(ride)
		seen[id] = true
	for id: String in riders.keys():
		if not seen.has(id):
			riders.erase(id)


func _put(ride: Ride) -> void:
	ride.along = ride.told_along
	ride.aside = ride.told_aside
	ride.speed = ride.told_speed
	ride.usual = ride.power


## Everyone where he was last told to be, for a still.
func snap() -> void:
	for ride: Ride in riders.values():
		_put(ride)
		_judge(ride, 0.1)


func advance(delta: float) -> void:
	if delta <= 0.0:
		return
	for ride: Ride in riders.values():
		_glide(ride, delta)
		_judge(ride, delta)


func _glide(ride: Ride, delta: float) -> void:
	ride.age += delta
	var late := clampf(ride.age - HOLD, 0.0, FADE)
	var run := minf(ride.age, HOLD) + late - late * late / (2.0 * FADE)
	var pace := ride.told_speed * clampf(1.0 - (ride.age - HOLD) / FADE, 0.0, 1.0)
	var goal := ride.told_along + ride.told_speed * run
	var off := goal - ride.along - pace * delta
	var before := ride.along
	if absf(off) > JUMP:
		ride.along = goal
		ride.speed = pace
	else:
		var mend := clampf(off * (1.0 - exp(-delta / CATCH_TIME)), -CATCH * delta, CATCH * delta)
		if absf(off) < 0.005:
			mend = off  # or one at rest would creep for ever
		# Who is ahead of his place waits for it; nobody rolls backwards.
		ride.along += maxf(pace * delta + mend, 0.0)
		ride.speed = (ride.along - before) / delta
	var to := lerpf(ride.aside, ride.told_aside, 1.0 - exp(-delta / CATCH_TIME))
	ride.aside = move_toward(ride.aside, to, SIDEWAYS * delta)


func _judge(ride: Ride, delta: float) -> void:
	if is_nan(ride.power):
		ride.sprint_for = 0.0
		return
	if is_nan(ride.usual):
		ride.usual = ride.power
	var over := ride.power > SPRINT_ALWAYS or (ride.power > SPRINT_LEAST \
		and ride.power > maxf(ride.usual * SPRINT_TIMES, ride.usual + SPRINT_MORE))
	var still := ride.sprinting() and (ride.sprint_for < SPRINT_HELD or ride.power > ride.usual * 1.35)
	if (over or still) and ride.speed > 3.0:
		ride.sprint_for += delta
	else:
		ride.sprint_for = 0.0
		ride.usual = lerpf(ride.usual, ride.power, 1.0 - exp(-delta / SLOW_TIME))


## Where `aside` metres from the middle of the application's road is on a
## world's: as it is near the middle, squeezed towards the edges.
static func lateral(aside: float) -> float:
	var out := maxf(absf(aside) - PLAIN, 0.0)
	return signf(aside) * (minf(absf(aside), PLAIN) + out * SQUEEZE)
