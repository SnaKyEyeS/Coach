extends RefCounted
## The step being ridden and what comes after it: what both ride screens tell of
## them, and how a step's progress, a step to come and the next step, opened in
## the last seconds, are drawn. The pieces that draw them are `b2/piece.gd`'s.

const Piece := preload("res://ui/screens/ride/b2/piece.gd")
## In the last seconds of a step the next one opens.
const CLOSING_S := 10.0
## A repeat of steps no longer than this is one row.
const SHORT_S := 60.0
## How many rows of the steps to come are drawn.
const ROWS := 3


## The step being ridden.
class Current extends RefCounted:
	var name := ""
	## What it asks for: "171 W · 90 % FTP".
	var detail := ""
	var countdown := ""
	## How far through it, 0 to 1.
	var progress := 0.0
	## "6:12 of 10:00".
	var done_text := ""
	var zone := 0


## A step to come, or a set of repeats in one row ("6 × 30 / 30 s", no length).
class Row extends RefCounted:
	var name := ""
	var length := ""
	var aim := ""
	var zone := 0

	func _init(row_name := "", row_length := "", row_aim := "", row_zone := 0) -> void:
		name = row_name
		length = row_length
		aim = row_aim
		zone = row_zone


static func zone_of(zone: Variant) -> int:
	return 0 if zone == null else int(zone)


## Whether the last seconds of a step that has another after it are counted down.
static func closing(workout: CoreTypes.RideWorkout, live: CoreTypes.LiveRide) -> bool:
	if workout == null or live.step == null:
		return false
	var at := int(live.step)
	var steps := workout.steps
	return at + 1 < steps.size() and live.step_left != null and live.step_left.s <= CLOSING_S \
		and steps[at].length.s > SHORT_S


## Of those seconds, the share still to go.
static func closing_left(live: CoreTypes.LiveRide) -> float:
	return live.step_left.s / CLOSING_S


## The step ridden now; null without one.
static func current(workout: CoreTypes.RideWorkout, live: CoreTypes.LiveRide) -> Current:
	if workout == null or live.step == null:
		return null
	var step := workout.steps[int(live.step)]
	var now := Current.new()
	now.name = step.name
	now.detail = str(live.step_target) if live.step_target != null else step.target_text
	now.countdown = live.step_left.text if live.step_left != null else ""
	now.progress = float(live.step_progress) if live.step_progress != null else 0.0
	if live.step_done_text != null:
		now.done_text = str(live.step_done_text)
	now.zone = zone_of(step.zone)
	return now


## The steps to come; what is left of a repeat of short ones is one row.
static func rows(workout: CoreTypes.RideWorkout, live: CoreTypes.LiveRide) -> Array[Row]:
	var list: Array[Row] = []
	if workout == null or live.step == null:
		return list
	var at := int(live.step)
	var steps := workout.steps
	var sets := workout.sets
	var i := at + 1
	while i < steps.size():
		var step := steps[i]
		var group: CoreTypes.RideSet = null
		if step.set != null:
			group = sets[int(step.set)]
		# The very next step stands for itself: it is what to get ready for.
		if group != null and i > at + 1 and step.length.s <= SHORT_S and group.last_step > i:
			list.append(Row.new(group.text, "", "", zone_of(steps[group.first_step].zone)))
			i = group.last_step + 1
			continue
		list.append(Row.new(step.name, step.length.text, step.target_text, zone_of(step.zone)))
		i += 1
	return list


## What is said of the rows that are not drawn; "" if there is none.
static func more(all: Array[Row]) -> String:
	var rest := all.size() - ROWS
	if rest <= 0:
		return ""
	if rest == 1:
		var last := all[-1]
		return "then " + " · ".join(PackedStringArray([last.name, last.length]))
	return "then %d more" % rest


## How far through the step, as a bar, and in words under it at `said_at`
## (x and baseline; nothing is written below 0).
static func paint_progress(piece: Piece, rect: Rect2, now: Current, said_at := Vector2(-1, -1),
		align := HORIZONTAL_ALIGNMENT_LEFT) -> void:
	piece.bar(piece.box(rect.position.x, rect.position.y, rect.size.x, rect.size.y), now.progress,
		piece.colour("track"), piece.zone_colour(now.zone))
	if said_at.x >= 0.0:
		piece.words(said_at.x, said_at.y, now.done_text, 13, "muted", "regular", align)


## A step to come on one line from `x0` to `x1`: its zone, name, length ending at
## `length_end` and what it asks. `y` is the row's top.
static func paint_row(piece: Piece, x0: float, x1: float, length_end: float, y: float, row: Row,
		size_name := 14) -> void:
	piece.tag(x0, y + 9, row.zone)
	var base := y + 25.0
	var aim := piece.words(x1, base, row.aim, size_name, "ink", "regular", HORIZONTAL_ALIGNMENT_RIGHT)
	var end := piece.px(x1) - aim
	if row.length:
		end = minf(piece.px(length_end), end - piece.px(10))
		end -= piece.write(Vector2(end, piece.px(base)), row.length, size_name, piece.ink("muted"),
			"regular", HORIZONTAL_ALIGNMENT_RIGHT)
	piece.words(x0 + 44, base, piece.fit(row.name, size_name, end - piece.px(x0 + 44 + 8)), size_name, "soft")


## The next step, open in a card: what to ride, big, and the seconds draining away.
static func paint_card(piece: Piece, rect: Rect2, row: Row, left: float, figure_size: int) -> void:
	var x := rect.position.x
	var y := rect.position.y
	Draw.rounded(piece, piece.box(x, y, rect.size.x, rect.size.y), piece.colour("next"), piece.px(8),
		piece.zone_colour(row.zone), maxi(1, int(piece.px(3))))
	var caption := "Next · " + row.name + (" · " + row.length if row.length else "")
	piece.words(x + 16, y + 26, piece.fit(caption.to_upper(), 14, piece.px(rect.size.x - 32), "regular", 1), 14,
		"ink", "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
	# The unit, if it ends with one, stands small beside the figure.
	var split := row.aim.rfind(" ")
	piece.figure(x + 16, rect.end.y - 48, row.aim.left(split) if split > 0 else row.aim,
		row.aim.substr(split + 1) if split > 0 else "", figure_size)
	piece.tag(rect.end.x - 54, rect.end.y - 44, row.zone)
	piece.bar(piece.box(x + 3, rect.end.y - 16, rect.size.x - 6, 10), left, piece.colour("drain"),
		piece.zone_colour(row.zone))
