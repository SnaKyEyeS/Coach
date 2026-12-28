extends VBoxContainer
## A plan at a glance: a bar for each of its weeks, the planned load filled as far
## as done, and the phases under them. Each week is a button. A followed plan's
## weeks have their number and their Monday under them; another's their name.

## A week was pressed: the command that opens it.
signal week_wanted(command: Variant)

## The bars, week 1 first.
var bars: Array[WeekBar] = []

## The room for a bar's load above it, and for each line under it.
const ABOVE := 16.0
const LINE := 16.0
const UNDER := 6.0


## `plan` is the opened plan, as the core has it; `open_week` the number of the
## week that is shown below.
func _init(plan: Dictionary, open_week: int, height: float) -> void:
	add_theme_constant_override("separation", 4)
	var weeks: Array = plan.weeks
	# The scale of the drawing: a week may have been ridden harder than planned.
	var top := maxf(float(plan.highest_load), 1.0)
	for week: Dictionary in weeks:
		top = maxf(top, float(week.done_load))
	var row := UI.hbox(0)
	row.custom_minimum_size.y = height
	for i in weeks.size():
		var week: Dictionary = weeks[i]
		var bar := WeekBar.new(week, top, bool(week.is_current), int(week.week) == open_week)
		var offer: Dictionary = week.open
		bar.pressed.connect(func() -> void: week_wanted.emit(offer.command))
		bar.disabled = offer.refused_text != null
		bars.append(bar)
		row.add_child(UI.expand(bar))
	add_child(row)
	add_child(Phases.new(plan.phases, weeks.size()))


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
		name = "Week %d" % int(data.week)
		set_meta("focus_key", name)
		tooltip_text = Format.text(data, "facts_text")
		mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
		custom_minimum_size.x = 24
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
		var date := Format.text(week, "monday_text")
		var base := size.y - (UNDER + (2 if date else 1) * LINE)
		var room := base - ABOVE
		var high := room * float(week.planned_load) / _top
		var wide := size.x - 8.0
		var box := Rect2(4, base - high, wide, high)
		draw_rect(box, Color(accent, 0.18))
		draw_rect(box, Color(accent, 0.9 if _now else 0.45), false, 1.0)
		var made := room * float(week.done_load) / _top
		draw_rect(Rect2(4, base - made, wide, made), accent)
		var said := Tokens.c("text" if _now or _open else "muted")
		_line(str(week.planned_load_text), base - maxf(high, made) - 4, said)
		# The number alone where the name of the week has no room.
		var label := str(week.label)
		if date or Draw.width(label, Tokens.size("tiny"), "medium") > size.x:
			label = str(int(week.week))
		_line(label, base + 15, Tokens.c("accent") if _now else said)
		if date:
			_line(date, base + 15 + LINE, Tokens.c("accent") if _now else said)

	## A line of words across the bar's width, with its baseline at `y`.
	func _line(words: String, y: float, ink: Color) -> void:
		draw_string(Fonts.face("medium"), Vector2(0, y), words, HORIZONTAL_ALIGNMENT_CENTER, size.x,
			Tokens.size("tiny"), ink)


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
			# The core counts weeks from 1.
			var from := (float(phase.first_week) - 1) * wide + 4
			var to := float(phase.last_week) * wide - 4
			draw_line(Vector2(from, 2), Vector2(to, 2), Tokens.c("line_strong"), 2.0)
			draw_string(font, Vector2(from, 18), str(phase.name), HORIZONTAL_ALIGNMENT_LEFT, to - from, tiny,
				Tokens.c("text"))
			draw_string(font, Vector2(from, 32), str(phase.span_text), HORIZONTAL_ALIGNMENT_LEFT, to - from, tiny,
				Tokens.c("muted"))
