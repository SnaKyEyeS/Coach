class_name Riders
extends Node3D
## The riders of a race in a built world: RiderField says where they are,
## RiderPose how they sit, RiderLooks what they wear, and this draws them. All of
## them together are one MultiMesh for each level of detail, and one for each
## level's shadows: at most six draw calls, however many there are.
##
## The data texture has one row for each rider: three texels for each part's
## place (the rows of a 3x4 matrix, in the rider's space), then a colour for
## each RiderLooks.Slot (the jersey's alpha is its pattern), then the road his
## shadow lies on and how much of him shows. See RiderShader.

const ROWS := 32  ## riders at most
## Metres from the eye to where the next level begins, and the slack that keeps
## one at the edge from going to and fro.
const REACH := [18.0, 60.0, 900.0]
const SLACK := 1.5
## Who is nearer to the eye than the rider by this and would cover him is left
## out, as is who is this close to the eye; see `_in_the_way`.
const NEARER := 0.8
const AT_THE_EYE := 4.2
const BESIDE_HIM := 50.0  ## px of the picture kept clear either side of him
## m over the ground, either side of the line from the eye to him, likewise:
## seen from above, the road up to him does not run straight down the picture.
const SIGHT := 1.2
const FADE_TIME := 0.3
const HEAD := Vector3(0, 1.66, -0.41)  ## over the helmet, in the upper body's space


class Member:
	var row := 0
	var pose := RiderPose.new()
	var colour := -1
	var level := 0
	var shows := 1.0
	var hidden := false
	var head := Vector3.ZERO  ## in the world, when last drawn
	var seen := false  ## drawn when last drawn
	var fresh := true  ## not yet drawn: he comes in as he is to be, not by a fade
	var jitter := 0.0


var field := RiderField.new()
var members := {}  ## id -> Member; the rider himself is not among them

var _world: World
var _route: Route
var _colours_of_the_world := {}
var _body: Array[MultiMesh] = []
var _shadow: Array[MultiMesh] = []
var _instances: Array[MultiMeshInstance3D] = []
var _shadow_material: ShaderMaterial
var _data := PackedFloat32Array()
var _texture: ImageTexture
var _free: Array = range(ROWS - 1, -1, -1)


func _init(world: World, route: Route) -> void:
	_world = world
	_route = route
	for part: String in ["black", "rim", "shoe", "skin"]:
		var own := world.rider_material(part) as ShaderMaterial
		var colour: Variant = own.get_shader_parameter("albedo") if own else null
		_colours_of_the_world[part] = colour if colour is Color else Color.GRAY
	_data.resize(RiderShader.WIDTH * ROWS * 4)
	_texture = ImageTexture.create_from_image(_image())
	# The world's own material, so that what the world does to its rider's (the
	# dapple of leaves, the dark of a tunnel) it does to theirs.
	var material := world.rider_material("jersey") as ShaderMaterial
	var rim: Variant = material.get_shader_parameter("rim")
	material.shader = RiderShader.body(material.shader)
	material.set_shader_parameter("rider_data", _texture)
	material.set_shader_parameter("rider_rim_base", rim if rim != null else 0.0)
	_shadow_material = world.rider_shadow() as ShaderMaterial
	if _shadow_material:
		_shadow_material.shader = RiderShader.shadow(_shadow_material.shader)
		_shadow_material.set_shader_parameter("rider_data", _texture)
	for level: int in RiderMesh.Level.values():
		var mesh := RiderMesh.get_level(level)
		_body.append(_multimesh(mesh, material, "Riders%d" % level))
		if _shadow_material:
			_shadow.append(_multimesh(mesh, _shadow_material, "Shadows%d" % level))


func _multimesh(mesh: Mesh, material: Material, node_name: String) -> MultiMesh:
	var multi := MultiMesh.new()
	multi.transform_format = MultiMesh.TRANSFORM_3D
	multi.use_custom_data = true
	multi.mesh = mesh
	multi.instance_count = ROWS
	multi.visible_instance_count = 0
	var node := MultiMeshInstance3D.new()
	node.name = node_name
	node.multimesh = multi
	node.material_override = material
	node.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	node.set_meta("kind", "(riders)")
	add_child(node)
	_instances.append(node)
	return multi


## See RiderField.tell. Riders who come get a row and their looks; who goes
## gives his row back.
func tell(list: Array) -> void:
	field.tell(list)
	for id: String in members.keys():
		if not field.riders.has(id):
			_free.append(members[id].row)
			members.erase(id)
	for id: String in field.riders:
		var ride: RiderField.Ride = field.riders[id]
		if id == RiderField.SELF:
			continue
		if not members.has(id):
			if _free.is_empty():
				continue
			var member := Member.new()
			member.row = _free.pop_back()
			member.jitter = RiderLooks.pick(id, "legs", 1000) / 1000.0
			member.pose.angle = TAU * member.jitter
			member.pose.spin = TAU * member.jitter * 7.0
			members[id] = member
			_dress(member, id, ride.colour)
		elif members[id].colour != ride.colour:
			_dress(members[id], id, ride.colour)


func _dress(member: Member, id: String, colour: int) -> void:
	member.colour = colour
	var look := RiderLooks.of(id, colour, _colours_of_the_world)
	for slot: int in RiderLooks.Slot.COUNT:
		var c: Color = (look.colours[slot] as Color).srgb_to_linear()
		c.a = look.pattern if slot == RiderLooks.Slot.JERSEY else 1.0
		_texel(member.row, RiderShader.COLOURS + slot, c.r, c.g, c.b, c.a)


## Rides everyone on by `delta` seconds. `s` is where the rider himself is.
func advance(delta: float, s: float) -> void:
	field.advance(delta)
	for id: String in members:
		var ride: RiderField.Ride = field.riders[id]
		var pose: RiderPose = members[id].pose
		_pose(pose, ride, _place_of(ride, s))
		pose.advance(ride.speed * delta, delta)


## Everyone where he was told to be, in the posture he would have there.
func settle(s: float) -> void:
	field.snap()
	for id: String in members:
		var ride: RiderField.Ride = field.riders[id]
		var member: Member = members[id]
		_pose(member.pose, ride, _place_of(ride, s))
		for i in 25:
			member.pose.advance(ride.speed * 0.12, 0.12)
		member.pose.angle = TAU * member.jitter


func _pose(pose: RiderPose, ride: RiderField.Ride, s: float) -> void:
	pose.grade = _route.grade(s)
	pose.bend = bend(_route, s)
	pose.cadence = ride.cadence(pose.grade)
	pose.sprinting = ride.sprinting()


## Metres along the route of one of the field, the rider himself being at `s`:
## as far from him as the application has them apart, so that a wheel is where
## the gap says, however far the view's own place has eased towards his.
func _place_of(ride: RiderField.Ride, s: float) -> float:
	var me: RiderField.Ride = field.riders.get(RiderField.SELF)
	var at := s + ride.along - me.along if me else ride.along
	return fposmod(at, _route.length) if _route.loop else at


## Where one stands at `s`, `lateral` metres right of the middle: [the point
## under him, the way he points, the road's curvature (right positive), its
## gradient].
static func on_road(route: Route, s: float, lateral: float) -> Array:
	var forward := route.forward(s, 6.0)
	var slope := route.grade(s)
	var at := route.point(s) + forward.cross(Vector3.UP) * lateral
	return [at + Vector3(0, 0.03, 0), (forward + Vector3.UP * slope).normalized(), bend(route, s), slope]


static func bend(route: Route, s: float) -> float:
	return route.forward(s + 6.0).dot(route.right(s - 6.0)) / 12.0


## Draws them as `camera` sees them, the rider himself at `s` (`own` where he
## stands); `drawn` turns metres along the route into where that is drawn (an
## open route's start), `to_sun` lays the shadows. `delta` 0: at once.
func draw(camera: Camera3D, s: float, own: Vector3, drawn: Callable, to_sun: Vector3, delta: float) -> void:
	var eye := camera.global_position
	var ahead := -camera.global_basis.z
	# His part of the picture and all below it, which is the road up to him.
	var zone := _box(camera, own, ahead).grow_individual(BESIDE_HIM, 0.0, BESIDE_HIM, 0.0)
	zone.end.y = camera.get_viewport().get_visible_rect().size.y
	var own_depth := (own + Vector3.UP - eye).dot(ahead)
	var counts := [0, 0, 0]
	for id: String in members:
		var member: Member = members[id]
		var ride: RiderField.Ride = field.riders[id]
		var at_s := _place_of(ride, s)
		member.seen = false
		# An open route ends; who is past its end is out of sight.
		if not _route.loop and at_s > _route.length + 1.0:
			continue
		at_s = drawn.call(maxf(at_s, 0.0) if not _route.loop else at_s)
		var stand := on_road(_route, at_s, RiderField.lateral(ride.aside))
		var at: Vector3 = stand[0]
		var basis := Basis.looking_at(stand[1], Vector3.UP) * Basis(Vector3.BACK, member.pose.throw - member.pose.roll)
		var frame := Transform3D(basis, at)
		var parts := member.pose.parts()
		member.head = frame * (parts[RiderPose.Part.UPPER] * HEAD)

		member.hidden = _in_the_way(camera, member.hidden, at, own, zone, own_depth)
		var goal := 0.0 if member.hidden else 1.0
		member.shows = goal if delta <= 0.0 or member.fresh else move_toward(member.shows, goal, delta / FADE_TIME)
		member.fresh = false
		if member.shows <= 0.0:
			continue
		var far := eye.distance_to(at)
		var level := member.level
		while level < REACH.size() and far > REACH[level] + (SLACK if delta > 0.0 else 0.0):
			level += 1
		while level > 0 and far < REACH[level - 1] - (SLACK if delta > 0.0 else 0.0):
			level -= 1
		member.level = level
		if level >= REACH.size():
			continue
		member.seen = true

		for part in parts.size():
			var t := parts[part]
			var k := part * 3
			_texel(member.row, k, t.basis.x.x, t.basis.y.x, t.basis.z.x, t.origin.x)
			_texel(member.row, k + 1, t.basis.x.y, t.basis.y.y, t.basis.z.y, t.origin.y)
			_texel(member.row, k + 2, t.basis.x.z, t.basis.y.z, t.basis.z.z, t.origin.z)
		var road := Basis.looking_at(stand[1], Vector3.UP)
		_texel(member.row, RiderShader.SHADOW_AT, at.x, at.y, at.z, _world.shadow_amount(at_s) * member.shows)
		_texel(member.row, RiderShader.SHADOW_UP, road.y.x, road.y.y, road.y.z, member.shows)
		var i: int = counts[level]
		counts[level] = i + 1
		var row := Color(member.row, 0, 0, 0)
		for multi: MultiMesh in [_body[level], _shadow[level] if _shadow_material else null]:
			if multi:
				multi.set_instance_transform(i, frame)
				multi.set_instance_custom_data(i, row)
	for level in _body.size():
		_body[level].visible_instance_count = counts[level]
		if _shadow_material:
			_shadow[level].visible_instance_count = counts[level]
	_texture.update(_image())
	# One box for them all: round the rider, as far as riders are drawn.
	var reach: float = REACH[-1]
	for node in _instances:
		node.custom_aabb = AABB(own - Vector3.ONE * reach, Vector3.ONE * reach * 2.0)
	if _shadow_material:
		_shadow_material.set_shader_parameter("shadow_sun", Rider.shadow_sun(to_sun))


func _image() -> Image:
	return Image.create_from_data(RiderShader.WIDTH, ROWS, false, Image.FORMAT_RGBAF, _data.to_byte_array())


func _texel(row: int, column: int, r: float, g: float, b: float, a: float) -> void:
	var at := (row * RiderShader.WIDTH + column) * 4
	_data[at] = r
	_data[at + 1] = g
	_data[at + 2] = b
	_data[at + 3] = a


## The part of the picture a rider at `at` takes, roughly.
static func _box(camera: Camera3D, at: Vector3, forward: Vector3) -> Rect2:
	var side := forward.cross(Vector3.UP).normalized()
	var box := Rect2(camera.unproject_position(at + Vector3.UP * 1.7), Vector2.ZERO)
	for p: Vector3 in [at, at + Vector3.UP + side * 0.3, at + Vector3.UP - side * 0.3]:
		box = box.expand(camera.unproject_position(p))
	return box


## Whether one at `at` stands between the eye and the rider: nearer than he by
## enough to be behind him on the road, and either near the line of sight to him,
## in his `zone` of the picture, or so close to the eye that he would fill it. Who was hidden needs more room to
## come back, so that nobody flickers at the edge.
func _in_the_way(camera: Camera3D, was: bool, at: Vector3, own: Vector3, zone: Rect2, own_depth: float) -> bool:
	var ahead := -camera.global_basis.z
	var depth := (at + Vector3.UP - camera.global_position).dot(ahead)
	if depth < (AT_THE_EYE - 1.2 if not was else AT_THE_EYE - 0.9):
		return true
	if own_depth - depth < (NEARER if not was else NEARER * 0.6):
		return false
	if depth < (AT_THE_EYE if not was else AT_THE_EYE + 0.3):
		return true
	var eye := camera.global_position
	var line := Vector2(own.x - eye.x, own.z - eye.z)
	var to := Vector2(at.x - eye.x, at.z - eye.z)
	var nearest := to - line * clampf(to.dot(line) / line.length_squared(), 0.0, 1.0)
	if nearest.length() < (SIGHT if not was else SIGHT + 0.3):
		return true
	return _box(camera, at, ahead).intersects(zone.grow(0.0 if not was else 30.0))


## The point in the world over a rider's head, and whether he is drawn.
func head(id: String) -> Array:
	var member: Member = members.get(id)
	return [member.head, member.seen and member.shows > 0.5] if member else [Vector3.ZERO, false]
