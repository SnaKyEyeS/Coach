class_name Ride
## The ride screen's widgets. Each draws itself and redraws only when what it
## shows changes.

const PANEL_FILL := Color(0.129, 0.129, 0.129, 0.94)


class Card extends Control:
	var data := {}
	var _key := ""
	var _panel := UI.box(PANEL_FILL, UI.LINE, 12, 0)

	func show_data(d: Dictionary) -> void:
		data = d
		var key := key_of(d)
		if key != _key:
			_key = key
			queue_redraw()

	func key_of(_d: Dictionary) -> String:
		return ""

	func _draw() -> void:
		draw_style_box(_panel, Rect2(Vector2.ZERO, size))
		if not data.is_empty():
			paint()

	func paint() -> void:
		pass

	func chip(at: Vector2, zone: int, filled: bool) -> void:
		var sb := UI.box(UI.ZONES[zone] if filled else Color.TRANSPARENT, UI.ZONES[zone], 4, 0)
		var r := Rect2(at, Vector2(28 if filled else 30, 19))
		draw_style_box(sb, r)
		UI.text(self, Vector2(r.get_center().x, at.y + 14), "Z%d" % (zone + 1), 12,
			UI.ON_ACCENT if filled else UI.ZONES[zone], "SemiBold", HORIZONTAL_ALIGNMENT_CENTER)


class Header extends Card:
	var zones: Array = []

	func key_of(d: Dictionary) -> String:
		return "%d %d %d" % [d.step, ceil(d.left_s), d.target]

	func paint() -> void:
		draw_rect(Rect2(29, 27, 8, 22), UI.ZONES[data.zone_of_step])
		UI.text(self, Vector2(47, 45), data.name, 22, UI.INK, "Medium")
		UI.text(self, Vector2(29, 74), "%d W · %d %% FTP" % [data.target, data.target_percent], 18, UI.MUTED)
		UI.text(self, Vector2(size.x / 2, 80), UI.clock(data.left_s), 76, UI.INK, "Medium", HORIZONTAL_ALIGNMENT_CENTER)
		UI.text(self, Vector2(size.x - 29, 45), "%s · %s" % [data.next_name, UI.clock(data.next_s)], 22, UI.INK, "Regular", HORIZONTAL_ALIGNMENT_RIGHT)
		UI.text(self, Vector2(size.x - 29, 74), "next · %d W" % data.next_watts, 18, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_RIGHT)


class Power extends Card:
	func key_of(d: Dictionary) -> String:
		return "%d %d %d" % [d.power, d.target, d.zone_of_step]

	func paint() -> void:
		UI.text(self, Vector2(25, 29), "POWER 3 S · PEDALS", 13, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
		var w := UI.text(self, Vector2(25, 141), str(data.power), 104, UI.INK, "Medium", HORIZONTAL_ALIGNMENT_LEFT, -2)
		UI.text(self, Vector2(25 + w + 10, 141), "W", 20, UI.MUTED)
		var r := size.x - 25
		var z: int = data.zone_of_step
		chip(Vector2(r - 30, 62), z, false)
		UI.text(self, Vector2(r - 38, 76), "TARGET", 13, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_RIGHT, 1)
		var uw := UI.text(self, Vector2(r, 120), "W", 18, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_RIGHT)
		UI.text(self, Vector2(r - uw - 10, 120), str(data.target), 40, UI.INK2, "Medium", HORIZONTAL_ALIGNMENT_RIGHT)
		var off: int = data.power - data.target
		var word := "on target" if absi(off) <= 8 else ("above target" if off > 0 else "below target")
		var colour := UI.GOOD if absi(off) <= 8 else UI.ZONES[3]
		var tw := UI.text(self, Vector2(r, 146), word, 18, colour, "Regular", HORIZONTAL_ALIGNMENT_RIGHT)
		draw_circle(Vector2(r - tw - 14, 140), 6, colour, true, -1.0, true)


class Number extends Card:
	var title := ""
	var unit := ""
	var field := ""

	func key_of(d: Dictionary) -> String:
		return "%d %d" % [d[field], d.get("heart_zone", 0)]

	func paint() -> void:
		var tw := UI.text(self, Vector2(25, 30), title, 13, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
		if field == "heart":
			chip(Vector2(25 + tw + 10, 16), data.heart_zone, true)
		var w := UI.text(self, Vector2(25, 141), str(data[field]), 104, UI.INK, "Medium", HORIZONTAL_ALIGNMENT_LEFT, -2)
		UI.text(self, Vector2(25 + w + 14, 141), unit, 20, UI.MUTED)


## Zone bar over the workout profile. A click on the upper part switches between
## the fixed power scale and time in zone.
class Bottom extends Card:
	const WIDTHS := [55.0, 20.0, 15.0, 15.0, 15.0, 30.0, 30.0]
	var workout := {}
	var by_time := false

	func key_of(d: Dictionary) -> String:
		# The needle moves in whole watts, the mark in whole seconds.
		return "%d %d %s" % [d.power, int(d.elapsed_s), by_time]

	func _gui_input(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if click and click.pressed and click.button_index == MOUSE_BUTTON_LEFT and click.position.y < 78:
			by_time = not by_time
			show_data(data)
			accept_event()

	func paint() -> void:
		var x0 := 25.0
		var full := size.x - 50.0
		var bounds: Array = workout.zone_bounds
		var zone: int = data.zone
		var widths: Array = WIDTHS
		var total := 200.0 - 20.0
		if by_time:
			widths = data.zone_s
			total = 0.0
			for s in widths:
				total += s
		var shown: Array = range(7).filter(func(i): return widths[i] > 0.0 or i == zone)
		var free := full - 3.0 * (shown.size() - 1)
		# The current zone keeps room for its label.
		var least := 56.0
		var extra := 0.0
		if by_time and free * widths[zone] / total < least:
			extra = least
		var x := x0
		var needle := x0
		for i in shown:
			var w: float = free * widths[i] / total
			if extra > 0.0:
				w = least if i == zone else (free - least) * widths[i] / (total - widths[zone])
			var colour: Color = UI.ZONES[i]
			if i == zone:
				var top := UI.box(Color(colour, 0.2), Color.TRANSPARENT, 5, 0)
				top.corner_radius_bottom_left = 0
				top.corner_radius_bottom_right = 0
				draw_style_box(top, Rect2(x, 17, w, 22))
				UI.text(self, Vector2(x + w / 2, 34), "Z%d" % (i + 1), 17, colour, "SemiBold", HORIZONTAL_ALIGNMENT_CENTER)
				draw_rect(Rect2(x, 39, w, 7), colour)
				var low: float = 0.0 if i == 0 else bounds[i - 1]
				var high: float = bounds[i] if i < 6 else workout.ftp * 2.0
				needle = x + w * clampf((data.power - low) / (high - low), 0.0, 1.0)
			else:
				draw_rect(Rect2(x, 39, w, 7), Color(colour, 0.6))
			if by_time:
				var t := UI.clock(data.zone_s[i])
				UI.text(self, Vector2(x + w / 2, 67), t if i == zone else "Z%d · %s" % [i + 1, t], 13, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_CENTER)
			else:
				var bw := 0.0
				if i < 6:
					bw = UI.text(self, Vector2(x + w, 67), str(bounds[i]), 13, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_RIGHT)
				if i != zone:
					UI.text(self, Vector2(x + (w - bw) / 2, 67), "Z%d" % (i + 1), 13, UI.MUTED, "Regular", HORIZONTAL_ALIGNMENT_CENTER)
			x += w + 3.0
		if not by_time:
			draw_style_box(UI.box(UI.INK, Color.TRANSPARENT, 2, 0), Rect2(needle - 1.5, 34, 3, 17))
		var r := Rect2(x0, 79, full, 28)
		UI.profile(self, r, workout.bars)
		var mx: float = x0 + full * data.elapsed_s / workout.total_s
		draw_rect(Rect2(mx - 1, r.position.y - 3, 2, r.size.y + 3), UI.INK)
