extends VBoxContainer
## The season at a glance: a bar for each week of the plan, its planned load
## filled as far as done, and the phases under them. Each week is a button.

## A week was pressed: the command that opens it.
signal week_wanted(command: Variant)

## The room for a bar's number above it and the week's date under it.
const ABOVE := 16.0
const BELOW := 22.0


## `active` is the plan followed, as the core has it; `open_monday` the week that
## is shown below, or "".
func _init(active: Dictionary, open_monday: String, height: float) -> void:
	add_theme_constant_override("separation", 4)
	var weeks: Array = active.get("weeks", [])
	# The scale of the drawing: a week may have been ridden harder than planned.
	var top := maxf(float(active.get("highest_load", 0.0)), 1.0)
	for week: Dictionary in weeks:
		top = maxf(top, float(week.totals.done_load))
	var row := UI.hbox(0)
	row.custom_minimum_size.y = height
	for i in weeks.size():
		var week: Dictionary = weeks[i]
		var bar := WeekBar.new(week, top, i == int(active.get("current_week", -1)),
			str(week.monday_date) == open_monday)
		var offer: Dictionary = week.open
		bar.pressed.connect(func() -> void: week_wanted.emit(offer.command))
		bar.disabled = offer.refused_text != null
		row.add_child(UI.expand(bar))
	add_child(row)
	add_child(Phases.new(active.get("phases", []), weeks.size()))


class WeekBar extends Button:
	var week: Dictionary
	var _top := 1.0
	var _now := false
	var _open := false

	func _init(data: Dictionary, top: float, now: bool, open: bool) -> void:
		week = data
		_top = top
		_now = now
		_open = open
		name = "Week " + str(data.monday_date)
		set_meta("focus_key", "week " + str(data.monday_date))
		tooltip_text = Format.text(data, "facts_text")
		mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
		custom_minimum_size.x = 30
		for state: String in ["normal", "hover", "pressed", "disabled", "focus", "hover_pressed"]:
			add_theme_stylebox_override(state, StyleBoxEmpty.new())
		mouse_entered.connect(queue_redraw)
		mouse_exited.connect(queue_redraw)
		focus_entered.connect(queue_redraw)
		focus_exited.connect(queue_redraw)

	func _draw() -> void:
		var accent := Tokens.c("accent")
		if _open or is_hovered():
			Draw.rounded(self, Rect2(Vector2.ZERO, size), Color(Tokens.c("text"), 0.09 if _open else 0.05), 6)
		if has_focus(true):
			draw_style_box(ThemeBuilder.focus_ring(6), Rect2(Vector2.ZERO, size))
		var base := size.y - BELOW
		var room := base - ABOVE
		var totals: Dictionary = week.totals
		var high := room * float(totals.planned_load) / _top
		var wide := size.x - 8.0
		var box := Rect2(4, base - high, wide, high)
		draw_rect(box, Color(accent, 0.18))
		draw_rect(box, Color(accent, 0.9 if _now else 0.45), false, 1.0)
		var made := room * float(totals.done_load) / _top
		draw_rect(Rect2(4, base - made, wide, made), accent)
		var said := Tokens.c("text" if _now or _open else "muted")
		draw_string(Fonts.face("medium"), Vector2(0, base - maxf(high, made) - 4), str(totals.planned_load_text),
			HORIZONTAL_ALIGNMENT_CENTER, size.x, Tokens.size("tiny"), said)
		draw_string(Fonts.face("medium"), Vector2(0, base + 15), str(week.monday_text), HORIZONTAL_ALIGNMENT_CENTER,
			size.x, Tokens.size("tiny"), accent if _now else said)


class Phases extends Control:
	var _phases: Array
	var _weeks := 1

	func _init(phases: Array, weeks: int) -> void:
		_phases = phases
		_weeks = maxi(weeks, 1)
		custom_minimum_size.y = 36
		resized.connect(queue_redraw)

	func _draw() -> void:
		var font := Fonts.face("medium")
		var tiny := Tokens.size("tiny")
		var wide := size.x / _weeks
		for phase: Dictionary in _phases:
			var from := float(phase.first_week) * wide + 4
			var to := (float(phase.last_week) + 1) * wide - 4
			draw_line(Vector2(from, 2), Vector2(to, 2), Tokens.c("line_strong"), 2.0)
			draw_string(font, Vector2(from, 18), str(phase.name), HORIZONTAL_ALIGNMENT_LEFT, to - from, tiny,
				Tokens.c("text"))
			draw_string(font, Vector2(from, 32), str(phase.dates_text), HORIZONTAL_ALIGNMENT_LEFT, to - from, tiny,
				Tokens.c("muted"))
