class_name RideCamera
extends RefCounted
## Behind and above the rider, framed for the app's tiles. The picture is
## 1920x1080; `free` is the band the tiles leave clear and `gap` the hole in the
## tiles below it, where the rider's wheels may sit. A world has three numbers
## (World.camera_rig): height, distance and how far the head turns to a view.

const FREE := Rect2(0, 160, 1920, 490)
const GAP := Rect2(690, 650, 500, 250)
const SIZE := Vector2(1920, 1080)
## The distance of a rig is meant at this field of view; a wider one moves the
## eye in, so that the rider keeps his size on screen.
const REF_FOV := 62.0
## How much of the road's slope the eye follows, so that climbs still show.
const FOLLOW := 0.2
## The rear tyre's contact, behind the rider's origin, and the rider's offset
## from the centre of the road.
const CONTACT := 0.42
const LATERAL := 0.45

var size := SIZE  ## the picture: 1080 high, as wide as the view's shape
var free := FREE
var gap := GAP
## Metres right of the middle of the road that the rider rides.
var lateral := LATERAL
## Metres the eye is moved to the right and up of where the rig puts it; a race
## camera still to be chosen (tools/rider_shots.gd).
var shift := Vector2.ZERO
var eye := Vector3.ZERO
var target := Vector3.FORWARD

var _value := {}
var _speed := {}


## "x,y,w,h" in picture pixels, or `fallback`.
static func rect(text: String, fallback: Rect2) -> Rect2:
	var v := text.split_floats(",")
	return Rect2(v[0], v[1], v[2], v[3]) if v.size() == 4 and v[2] > 0 and v[3] > 0 else fallback


## Critically damped approach of the named value to `goal`.
func _damp(key: String, goal: float, time: float, delta: float, snap: bool) -> float:
	if snap or not _value.has(key):
		_value[key] = goal
		_speed[key] = 0.0
		return goal
	var w := 2.0 / time
	var x := w * delta
	var k := 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x)
	var change: float = _value[key] - goal
	var temp: float = (_speed[key] + w * change) * delta
	_speed[key] = (_speed[key] - w * temp) * k
	_value[key] = goal + (change + temp) * k
	return _value[key]


## Sets `eye` and `target` for the rider at `s`. `vista` is 0 to 1 and `side`
## the side it lies on; `hook` is World.camera, which has the last word on the
## place and heading, never on where the rider sits in the picture.
func place(route: Route, s: float, rig: Dictionary, fov: float, vista: float, side: float,
		hook: Callable, delta: float, snap: bool) -> void:
	var f := size.y * 0.5 / tan(deg_to_rad(fov) * 0.5)
	var ref := size.y * 0.5 / tan(deg_to_rad(REF_FOV) * 0.5)
	var grade := _damp("grade", (route.grade(s - 6.0) + route.grade(s) + route.grade(s + 6.0)) / 3.0, 0.8, delta, snap)
	var height: float = rig.get("height", 2.8) - clampf(grade, 0.0, 0.1) * 5.0
	var distance: float = rig.get("distance", 5.2) * f / ref
	# Where the wheels and the flat horizon belong.
	var wheels := gap.end.y - 20.0
	var drop := atan((wheels - size.y * 0.5) / f)
	var pitch := atan(height / distance) - drop  # downwards
	var horizon := clampf(size.y * 0.5 - f * tan(pitch), free.position.y + 60.0, free.end.y - 60.0)
	pitch = atan((size.y * 0.5 - horizon) / f)
	distance = height / tan(pitch + drop)

	var contact := route.point(s - CONTACT) + route.right(s) * lateral
	var from := s - CONTACT - distance
	var back := route.point(from)
	if not route.loop and from < 0.0:
		back = route.point(0.0) + route.forward(0.0) * from
	var pos := back + route.right(from) * lateral * 0.3
	pos.y = contact.y + height
	if shift != Vector2.ZERO:
		pos += route.right(s) * shift.x + Vector3.UP * shift.y

	# Head: along the road ahead, turned to a view.
	var ahead := route.point(s + 14.0) + route.right(s + 14.0) * lateral * 0.5 - pos
	var yaw := atan2(ahead.x, -ahead.z)
	yaw += _damp("turn", side * vista * float(rig.get("turn", 0.22)), 1.2, delta, snap)
	var p := pitch - atan(grade) * FOLLOW
	var aim := pos + Vector3(sin(yaw) * cos(p), -sin(p), -cos(yaw) * cos(p)) * 10.0
	var view: Array = hook.call(s, pos, aim)
	pos = view[0]
	aim = view[1]

	# The tiles have the last word: heading and pitch are bent until the rear
	# wheel is in the gap.
	var d: Vector3 = (aim - pos).normalized()
	yaw = atan2(d.x, -d.z)
	p = -asin(clampf(d.y, -1.0, 1.0))
	var to := contact - pos
	var bearing := wrapf(atan2(to.x, -to.z) - yaw, -PI, PI)
	var reach := Vector2(to.x, to.z).length() * cos(bearing)
	if reach > 0.5:
		yaw += bearing - clampf(bearing, atan((gap.position.x + 90.0 - size.x * 0.5) / f),
			atan((gap.end.x - 90.0 - size.x * 0.5) / f))
		var below := atan2(-to.y, reach)  # downwards to the wheel
		p = clampf(p, below - atan((gap.end.y - size.y * 0.5) / f), below - atan((gap.end.y - 90.0 - size.y * 0.5) / f))
	# Smoothed as heading and pitch, so that speed does not change the framing.
	if _value.has("yaw") and not snap:
		yaw = _value.yaw + wrapf(yaw - _value.yaw, -PI, PI)
	yaw = _damp("yaw", yaw, 0.35, delta, snap)
	p = _damp("pitch", p, 0.35, delta, snap)
	var lift := _damp("lift", pos.y - contact.y, 0.6, delta, snap)
	eye = Vector3(pos.x, contact.y + lift, pos.z)
	target = eye + Vector3(sin(yaw) * cos(p), -sin(p), -cos(yaw) * cos(p)) * 10.0
