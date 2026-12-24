class_name ZoneBar
extends RideWidget
## The zone bar (form 6D). On the fixed power scale the zone ridden in is raised
## with its name and a needle shows the power; a click switches to the time spent
## in each zone so far, and back. No button.
## A rider without an FTP has no zones: the core's sentence stands in the bar's place.

const GAP := 3.0
const GLIDE := 0.3
const SNAP := 0.012
const TIME_LEAST := 56.0

var by_time := false
## Height of the bar, its raised zone included, in design units.
var bar_height := 40.0
var label_gap := 10.0
var label_size := 14
var _needle := -1.0
var _from := -1.0
var _to := -1.0
var _since := 0.0


func _init() -> void:
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	tooltip_text = "Switch between the power scale and time in zone"
	set_process(false)


## The height the bar and its labels take, in design units.
func design_height() -> float:
	return bar_height + label_gap + 17.0


func show_setup(ride_setup: Dictionary) -> void:
	super(ride_setup)
	var none := not missing().is_empty()
	mouse_default_cursor_shape = Control.CURSOR_ARROW if none else Control.CURSOR_POINTING_HAND
	tooltip_text = "" if none else "Switch between the power scale and time in zone"


## Why there is no bar, in the core's sentence; "" if there is one.
func missing() -> String:
	return Format.text(setup, "no_ftp_text")


## The height the sentence takes at this width.
func missing_height() -> float:
	return Fonts.face().get_multiline_string_size(missing(), HORIZONTAL_ALIGNMENT_CENTER,
		_sentence_width(), fs(label_size)).y


func _sentence_width() -> float:
	return size.x - 2.0 * px(30.0)


func toggle() -> void:
	if not missing().is_empty():
		return
	by_time = not by_time
	queue_redraw()


func _gui_input(event: InputEvent) -> void:
	var click := event as InputEventMouseButton
	if click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT:
		toggle()
		accept_event()


func key_of(d: Dictionary) -> String:
	var times := []
	for entry in d.get("zone_times", []):
		times.append(entry.time.text)
	return str([d.get("power_zone"), d.get("needle"), times if by_time else []])


func show_live(snapshot: Dictionary) -> void:
	var needle: Variant = snapshot.get("needle")
	_aim(-1.0 if needle == null else float(needle))
	super(snapshot)


## The needle glides to a new place; small moves jump.
func _aim(target: float) -> void:
	if is_equal_approx(target, _to):
		return
	var glides := _needle >= 0.0 and target >= 0.0 and absf(target - _needle) >= SNAP
	_from = _needle if glides else target
	_to = target
	_since = 0.0
	_needle = _from
	set_process(glides)
	queue_redraw()


func is_gliding() -> bool:
	return is_processing()


func needle() -> float:
	return _needle


func _process(delta: float) -> void:
	_since += delta
	var left := 1.0 - minf(_since / GLIDE, 1.0)
	_needle = _to - (_to - _from) * left * left
	if left <= 0.0:
		set_process(false)
	queue_redraw()


## The segments drawn now: {zone, x, w, start, end, label, current}.
func segments() -> Array:
	var pad := px(30.0)
	var width := size.x - 2.0 * pad
	var current := int(live.get("power_zone")) if live.get("power_zone") != null else 0
	var list := []
	if by_time:
		for entry in live.get("zone_times", []):
			if float(entry.share) > 0.0 or int(entry.zone) == current:
				list.append({"zone": int(entry.zone), "weight": float(entry.share),
					"label": entry.time.text})
	else:
		for entry in setup.get("zone_bar", []):
			list.append({"zone": int(entry.zone), "weight": float(entry.end) - float(entry.start),
				"start": float(entry.start), "end": float(entry.end), "upper": entry.get("upper_w")})
	var total := 0.0
	for segment in list:
		segment.current = segment.zone == current
		total += segment.weight
	if list.is_empty() or total <= 0.0:
		return []
	var free := width - px(GAP) * (list.size() - 1)
	var least := px(TIME_LEAST)
	var reserved := {}
	if by_time:
		# The zone ridden in keeps room for its name.
		for segment in list:
			if segment.current and free * segment.weight / total < least:
				reserved = segment
	var x := pad
	for segment in list:
		var w: float = free * segment.weight / total
		if not reserved.is_empty():
			w = least if segment == reserved else (free - least) * segment.weight / maxf(total - reserved.weight, 1e-6)
		segment.x = x
		segment.w = w
		x += w + px(GAP)
	return list


func paint() -> void:
	if not missing().is_empty():
		var top_of := (size.y - missing_height()) / 2.0
		draw_multiline_string(Fonts.face(), Vector2(px(30.0), top_of + Fonts.face().get_ascent(fs(label_size))),
			missing(), HORIZONTAL_ALIGNMENT_CENTER, _sentence_width(), fs(label_size), -1, Tokens.c("muted"))
		return
	var list := segments()
	if list.is_empty():
		return
	var top := px(10)
	var bottom := top + px(bar_height)
	var line := px(7)
	var labels := bottom + px(label_gap) + px(label_size)
	var muted := Tokens.c("muted")
	var needle_x := -1.0
	for i in list.size():
		var segment: Dictionary = list[i]
		var x: float = segment.x
		var w: float = segment.w
		var colour := Tokens.zone(segment.zone)
		var radius := [0, 0, 0, 0]
		if i == 0:
			radius[0] = int(px(4))
			radius[3] = int(px(4))
		if i == list.size() - 1:
			radius[1] = int(px(4))
			radius[2] = int(px(4))
		if segment.current:
			Draw.corners(self, Rect2(x, top, w, bottom - top - line), Color(colour, 0.2),
				[int(px(5)), int(px(5)), 0, 0])
			write(Vector2(x + w / 2.0, top + px(bar_height - 7) / 2.0 + px(6)), "Z%d" % segment.zone, 17,
				Tokens.zone_ink(segment.zone), "semibold", HORIZONTAL_ALIGNMENT_CENTER)
			draw_rect(Rect2(x, bottom - line, w, line), colour)
		else:
			Draw.corners(self, Rect2(x, bottom - line, w, line), Color(colour, 0.6), radius)
		if not by_time and _needle >= 0.0 and _needle >= segment.start - 1e-4 and _needle <= segment.end + 1e-4:
			needle_x = x + w * clampf((_needle - segment.start) / maxf(segment.end - segment.start, 1e-6), 0.0, 1.0)
		if by_time:
			var text: String = segment.label if segment.current else "Z%d · %s" % [segment.zone, segment.label]
			if advance(text, label_size) > w:
				text = "Z%d" % segment.zone if advance("Z0", label_size) <= w else ""
			write(Vector2(x + w / 2.0, labels), text, label_size, muted, "regular", HORIZONTAL_ALIGNMENT_CENTER)
		else:
			var bound := 0.0
			if segment.upper != null:
				bound = write(Vector2(x + w, labels), Format.whole(segment.upper), label_size, muted,
					"regular", HORIZONTAL_ALIGNMENT_RIGHT)
			if not segment.current:
				write(Vector2(x + (w - bound) / 2.0, labels), "Z%d" % segment.zone, label_size, muted,
					"regular", HORIZONTAL_ALIGNMENT_CENTER)
	if needle_x >= 0.0:
		Draw.rounded(self, Rect2(needle_x - px(1.5), bottom - px(12), px(3), px(17)), Tokens.c("text"), px(2))
