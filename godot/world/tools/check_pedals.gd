extends SceneTree
## Turns the rider's cranks at a known cadence and fails if he pedals backwards:
## each foot must go forwards (-z) over the top, down at the front, back along
## the bottom and up behind, with the chainring and the wheels turning the same
## way. Exit code 1 if not.
##
## Usage: godot --headless --path harness -s tools/check_pedals.gd

const RPM := 90.0
const SPEED := 8.0  # m/s
const DT := 1.0 / 60.0


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var rider := Rider.new(World.load_world(World.ids()[0]))
	root.add_child(rider)
	rider.cadence = RPM
	var wrong := PackedStringArray()
	for f in int(2.0 * 60.0 / RPM / DT):
		var before := _places(rider)
		rider.advance(SPEED * DT, DT)
		var now := _places(rider)
		for i in 2:
			# The foot about the bottom bracket, seen from the rider's right:
			# (forwards, up). Turning forwards is clockwise there.
			var a: Vector2 = before.feet[i]
			var b: Vector2 = now.feet[i]
			if a.cross(b) >= 0.0:
				wrong.append("foot %d moves backwards at frame %d (%s to %s)" % [i, f, a, b])
		for turning: String in ["chainring", "wheel"]:
			var turned := angle_difference(before[turning], now[turning])
			if turned >= 0.0:
				wrong.append("%s turns backwards at frame %d" % [turning, f])
	for line in wrong.slice(0, 4):
		printerr(line)
	print("pedals: %s" % ("forwards" if wrong.is_empty() else "WRONG, %d faults" % wrong.size()))
	quit(0 if wrong.is_empty() else 1)


func _places(rider: Rider) -> Dictionary:
	var feet: Array[Vector2] = []
	for leg: Array in rider._legs:
		var at: Vector3 = (leg[2] as Node3D).position - Rider.BB
		feet.append(Vector2(-at.z, at.y))
	return {"feet": feet, "chainring": rider._chainring.rotation.x, "wheel": rider._wheels[0].rotation.x}
