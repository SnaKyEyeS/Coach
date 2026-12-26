class_name RiderPose
extends RefCounted
## How a rider sits and pedals: the posture eased from what he does, and from it
## the place of every moving part of rider and bicycle. No nodes and no meshes,
## so that the view's own rider (a node per part) and the riders of a field
## (one instanced mesh, riders.gd) move alike.
##
## Postures: on the hoods; out of the saddle when it is steep and the cadence
## low; out of the saddle, low and in the drops, when he sprints; freewheeling,
## pedals level and back low, on descents or at cadence 0; and, in a race,
## stopped: over the top tube with the left foot on the road, the bike leant on
## to it and the other pedal up, ready to push off.

## The parts, in the order of `parts()`. Arms: upper arm and forearm, left then
## right. Legs: thigh, shin, foot, crank and pedal, left then right.
enum Part {BODY, REAR_WHEEL, FRONT_WHEEL, CHAINRING, HIPS, UPPER, ARMS, LEGS = 10, COUNT = 20}

const WHEEL := 0.34
const CRANK := 0.17
const THIGH := 0.45
const SHIN := 0.45
const UPPER_ARM := 0.256
const FOREARM := 0.261
const BB := Vector3(0, 0.27, 0.0)
const REAR := Vector3(0, WHEEL, 0.42)
const FRONT := Vector3(0, WHEEL, -0.60)
const PELVIS := Vector3(0, 1.0, 0.19)
const CHAINRING_AT := BB + Vector3(0.055, 0, 0)
const STOPPED := 0.5  ## m/s: slower than this he may put a foot down
const STOPPED_CRANK := -0.94  ## rad: the right pedal up and forward
const STOPPED_LEAN := 0.07  ## rad, to the left
const FOOT_DOWN := Vector3(-0.27, 0.04, -0.02)  ## the left sole on the road

## Pedalling rate in rev/min, if it is known; below 0 it is guessed from the
## speed.
var cadence := -1.0
var grade := 0.0  ## of the road under him, rise over run
var bend := 0.0  ## curvature of the road, 1/m, positive to the right
var sprinting := false
## Whether he puts a foot down when he stops. The view's own rider does not,
## outside a race.
var may_rest := false
## Lean into the bend, radians about the direction of travel, for whoever
## places the rider.
var roll := 0.0
## How far the bike is thrown to the side under him when he stands, radians,
## likewise.
var throw := 0.0
var angle := 0.9  ## of the cranks
var spin := 0.0  ## of the wheels

var _stand := 0.0
var _tuck := 0.0
var _sprint := 0.0
var _effort := 0.0
var _rest := 0.0


## `distance` metres ridden in `delta` seconds.
func advance(distance: float, delta: float) -> void:
	spin = fmod(spin + distance / WHEEL, TAU)
	var speed := distance / delta if delta > 0.0 else 0.0
	var rpm := cadence
	if rpm < 0.0:
		rpm = 0.0 if speed < 0.3 or grade < -0.04 else clampf(52.0 + speed * 4.2, 55.0, 96.0)
	var stopped := may_rest and delta > 0.0 and speed < STOPPED
	if stopped:
		rpm = 0.0
	var coasting := speed > 2.0 and rpm < 1.0
	var sprint := sprinting and speed > 2.0 and rpm > 1.0
	var standing := sprint or (speed > 0.3 and grade > 0.08 and rpm > 1.0 and rpm < 75.0)
	var ease := 1.0 - exp(-delta * 3.0)
	_stand = lerpf(_stand, 1.0 if standing else 0.0, ease)
	_tuck = lerpf(_tuck, 1.0 if coasting else 0.0, ease)
	_sprint = lerpf(_sprint, 1.0 if sprint else 0.0, ease)
	angle = fmod(angle + delta * TAU * rpm / 60.0, TAU)
	if coasting:
		# The cranks come to rest level.
		angle = lerp_angle(angle, 0.0 if cos(angle) > 0.0 else PI, ease)
	_rest = lerpf(_rest, 1.0 if stopped else 0.0, ease)
	if stopped:
		angle = lerp_angle(angle, STOPPED_CRANK, ease)
	_effort = clampf(rpm / 90.0, 0.0, 1.0)
	var lean := atan(speed * speed * bend / 9.81)
	roll = lerpf(roll, clampf(lean, -0.3, 0.3), ease)
	# Out of the saddle the bike is thrown from side to side under him.
	throw = sin(angle) * (0.085 + 0.075 * _sprint) * _stand + STOPPED_LEAN * _rest


## Stopped at once, a foot on the road: for one who is first seen standing.
func halt() -> void:
	_rest = 1.0
	_stand = 0.0
	_tuck = 0.0
	_sprint = 0.0
	_effort = 0.0
	angle = STOPPED_CRANK
	roll = 0.0
	throw = STOPPED_LEAN


## 0 riding, 1 standing with a foot down.
func rest() -> float:
	return _rest


## Every part in the rider's space, indexed by `Part`.
func parts() -> Array[Transform3D]:
	var out: Array[Transform3D] = []
	out.resize(Part.COUNT)
	out[Part.BODY] = Transform3D.IDENTITY
	out[Part.REAR_WHEEL] = Transform3D(Basis(Vector3.RIGHT, -spin), REAR)
	out[Part.FRONT_WHEEL] = Transform3D(Basis(Vector3.RIGHT, -spin), FRONT)
	out[Part.CHAINRING] = Transform3D(Basis(Vector3.RIGHT, -angle), CHAINRING_AT)
	# The hips rock and the shoulders answer them.
	var rock := sin(angle) * _effort
	var rise := Vector3(-throw * 0.6, 0.14, -0.17) * _stand + Vector3(0, 0.0, -0.04) * _sprint
	if _rest > 0.0:
		rise += Vector3(0, -0.06, -0.2) * _rest
	out[Part.HIPS] = Transform3D(Basis(), rise)
	# The trunk turns about the hips: lower when freewheeling, up when standing,
	# down over the bars in a sprint.
	var turn := Basis.from_euler(Vector3(-0.13 * _tuck + 0.06 * _stand - 0.25 * _sprint + 0.2 * _rest, rock * 0.02,
		-rock * 0.028 - throw * 0.5))
	var sway := Vector3(rock * 0.008, absf(cos(angle)) * 0.006 * _effort, 0)
	var upper := Transform3D(turn, PELVIS + rise + sway - turn * PELVIS)
	out[Part.UPPER] = upper
	for i in 2:
		var x := -1.0 if i == 0 else 1.0
		var shoulder := upper * Vector3(0.162 * x, 1.325, -0.245)
		var hand := Vector3(0.198 * x, 0.945, -0.55)
		if _sprint > 0.0:
			hand = hand.lerp(Vector3(0.2 * x, 0.8, -0.56), _sprint)
		_reach(out, Part.ARMS + 2 * i, shoulder, hand, UPPER_ARM, FOREARM, Vector3(x, -0.45, 0.25))
	for i in 2:
		var x := -1.0 if i == 0 else 1.0
		var a := angle + PI * i
		var at := Part.LEGS + 5 * i
		# As the angle grows the pedal goes over the top forwards, towards -z.
		var pedal := BB + Vector3(0.135 * x, sin(a) * CRANK, cos(a) * CRANK)
		var hip := PELVIS + rise + Vector3(0.092 * x + rock * 0.008, -0.02 - x * rock * 0.012, -0.02)
		# The foot tips toe-down at the bottom and behind.
		var tip := 0.28 + 0.22 * cos(a + 0.6)
		var sole := Basis(Vector3.RIGHT, -tip)
		var foot := Transform3D(sole, pedal)
		if i == 0 and _rest > 0.0:
			foot = foot.interpolate_with(Transform3D(Basis(), FOOT_DOWN), _rest)
		var ankle := foot * Vector3(0, 0.1, 0.09)
		_reach(out, at, hip, ankle, THIGH, SHIN, Vector3(x * 0.12, 0, -1))
		out[at + 2] = foot
		# The crank is a rod of length 1, stretched.
		var from := BB + Vector3(0.085 * x, 0, 0)
		var to := pedal - Vector3(0.04 * x, 0, 0)
		out[at + 3] = _aim(from, to, from.distance_to(to))
		out[at + 4] = Transform3D(Basis(), pedal)
	return out


## Two bones from `root` to `end`, the joint between them bent towards `pole`,
## into `out[at]` and `out[at + 1]`.
func _reach(out: Array[Transform3D], at: int, root: Vector3, end: Vector3, a: float, b: float, pole: Vector3) -> void:
	var to := end - root
	var reach := minf(to.length(), a + b - 0.004)
	var dir := to.normalized()
	var along := (a * a - b * b + reach * reach) / (2.0 * reach)
	var off := sqrt(maxf(a * a - along * along, 0.0))
	var bent := (pole - dir * dir.dot(pole)).normalized()
	var joint := root + dir * along + bent * off
	out[at] = _aim(root, joint)
	out[at + 1] = _aim(joint, root + dir * reach)


## A limb's local +y turned from `a` towards `b`, its x staying sideways, its
## length as built unless `stretch` says otherwise.
static func _aim(a: Vector3, b: Vector3, stretch := 1.0) -> Transform3D:
	var y := (b - a).normalized()
	var x := (Vector3.RIGHT - y * y.x).normalized()
	var basis := Basis(x, y, x.cross(y))
	if stretch != 1.0:
		basis.y *= stretch
	return Transform3D(basis, a)
