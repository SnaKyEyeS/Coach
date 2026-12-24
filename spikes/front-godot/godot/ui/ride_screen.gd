extends Control
## The ride screen, laid over the 3D view.

var header: Ride.Header
var power: Ride.Power
var heart: Ride.Number
var cadence: Ride.Number
var bottom: Ride.Bottom
var workout := {}


func _init(w: Dictionary) -> void:
	workout = w
	set_anchors_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_IGNORE
	header = Ride.Header.new()
	_pin(header, Vector4(0.5, 0, 0.5, 0), Vector4(-450, 16, 450, 118))
	power = Ride.Power.new()
	_pin(power, Vector4(0, 1, 0, 1), Vector4(16, -318, 516, -148))
	heart = Ride.Number.new()
	heart.title = "HEART RATE"
	heart.unit = "bpm"
	heart.field = "heart"
	_pin(heart, Vector4(1, 1, 1, 1), Vector4(-546, -318, -270, -148))
	cadence = Ride.Number.new()
	cadence.title = "CADENCE"
	cadence.unit = "rpm"
	cadence.field = "cadence"
	_pin(cadence, Vector4(1, 1, 1, 1), Vector4(-258, -318, -16, -148))
	bottom = Ride.Bottom.new()
	bottom.workout = w
	bottom.mouse_default_cursor_shape = CURSOR_POINTING_HAND
	_pin(bottom, Vector4(0, 1, 1, 1), Vector4(16, -135, -16, -16))


func _pin(c: Control, anchors: Vector4, offsets: Vector4) -> void:
	add_child(c)
	c.anchor_left = anchors.x
	c.anchor_top = anchors.y
	c.anchor_right = anchors.z
	c.anchor_bottom = anchors.w
	c.offset_left = offsets.x
	c.offset_top = offsets.y
	c.offset_right = offsets.z
	c.offset_bottom = offsets.w


func apply(s: Dictionary) -> void:
	var step: Dictionary = workout.bars[mini(s.step, workout.bars.size() - 1)]
	s.zone_of_step = step.zone
	for c in [header, power, heart, cadence, bottom]:
		c.show_data(s)
