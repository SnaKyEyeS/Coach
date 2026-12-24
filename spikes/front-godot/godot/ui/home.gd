extends Control
## Calendar, the next session, the coach and the session popover.

signal ride_requested

const DONE_FILL := Color("26282c")
const MONTHS := ["", "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
const TODAY := "2026-12-24"

var app: Object
var entries: Array = []
var popover: Control
var chat: Control
var side: Control
var scroll: ScrollContainer
var month_label: Label
var _weeks: Array = []  ## [row, monday unix time]
var _today_row: Control
var _chat_list: VBoxContainer
var _chat_scroll: ScrollContainer
var _answer: RichTextLabel
var _answer_text := ""
var input: LineEdit


## A session in a day of the calendar.
class SessionCard extends Control:
	signal opened
	var entry := {}
	var _hover := false

	func _init(e: Dictionary) -> void:
		entry = e
		focus_mode = FOCUS_ALL
		mouse_default_cursor_shape = CURSOR_POINTING_HAND
		custom_minimum_size = Vector2(0, 138 if e.done else 108)
		clip_contents = true
		mouse_entered.connect(func(): _set_hover(true))
		mouse_exited.connect(func(): _set_hover(false))
		focus_entered.connect(queue_redraw)
		focus_exited.connect(queue_redraw)

	func _set_hover(on: bool) -> void:
		_hover = on
		queue_redraw()

	func _gui_input(event: InputEvent) -> void:
		var click := event as InputEventMouseButton
		if (click and not click.pressed and click.button_index == MOUSE_BUTTON_LEFT) or event.is_action_pressed("ui_accept"):
			accept_event()
			opened.emit()

	func _draw() -> void:
		var r := Rect2(Vector2.ZERO, size)
		var edge := UI.LINE if entry.done else Color("687285")
		if _hover or has_focus():
			edge = UI.ACCENT
		var fill := DONE_FILL if entry.done else Color.TRANSPARENT
		if _hover:
			fill = fill.lerp(Color(1, 1, 1, 0.08), 0.5)
		draw_style_box(UI.box(fill, edge, 8, 0), r)
		if entry.done:
			var head := UI.box(UI.LINE, Color.TRANSPARENT, 7, 0)
			head.corner_radius_bottom_left = 0
			head.corner_radius_bottom_right = 0
			draw_style_box(head, Rect2(1, 1, size.x - 2, 34))
		# A narrow column (a zoomed window with the chat open) shows less.
		var narrow := size.x < 100.0
		var time := UI.clock(entry.duration_s / 60.0) if narrow else UI.hours(entry.duration_s)
		UI.text(self, Vector2(8 if narrow else 10, 23), time, 15, UI.INK, "Medium")
		var y := 36.0
		if entry.done:
			if not narrow:
				UI.text(self, Vector2(size.x - 10, 23), "%d km" % entry.km, 12, UI.INK2, "Regular", HORIZONTAL_ALIGNMENT_RIGHT)
			var x := 8.0 if narrow else 10.0
			x += UI.text(self, Vector2(x, 52), str(entry.hr) if narrow else "%d bpm" % entry.hr, 12, Color("e0899a")) + 8
			UI.text(self, Vector2(x, 52), str(entry.np) if narrow else "%d W" % entry.np, 12, UI.ZONES[3])
			UI.text(self, Vector2(10, 68), "Load %d" % entry.load, 12, UI.INK2)
			y = 76.0
		UI.profile(self, Rect2(8, y, size.x - 16, 24), entry.bars, 0.0 if narrow else 1.0, 1)
		var f: Font = UI.fonts.Regular
		draw_multiline_string(f, Vector2(10, y + 40), entry.name, HORIZONTAL_ALIGNMENT_LEFT, size.x - 16, 12, 2, UI.INK)


class Bars extends Control:
	var bars: Array
	func _init(b: Array, height: int) -> void:
		bars = b
		custom_minimum_size.y = height
	func _draw() -> void:
		UI.profile(self, Rect2(Vector2.ZERO, size), bars)


func _init(core: Object) -> void:
	app = core
	entries = app.calendar()
	set_anchors_preset(PRESET_FULL_RECT)
	var root := UI.vbox(0)
	root.set_anchors_preset(PRESET_FULL_RECT)
	add_child(root)
	root.add_child(_top_bar())
	root.add_child(_rule())
	var body := UI.hbox(24)
	body.size_flags_vertical = SIZE_EXPAND_FILL
	var bm := UI.margin(body, 24, 16)
	bm.size_flags_vertical = SIZE_EXPAND_FILL
	root.add_child(bm)
	body.add_child(_calendar())
	side = _side()
	body.add_child(side)
	chat = _chat()
	chat.visible = false
	body.add_child(chat)
	root.add_child(_rule())
	var status := UI.hbox(22)
	for d in ["●  Trainer · KICKR CORE", "●  Power · Assioma pedals", "○  Heart rate · Polar H10, not seen yet"]:
		var dot := UI.label(d.left(1), 13, UI.GOOD if d.begins_with("●") else UI.MUTED)
		status.add_child(UI.hbox(8, [dot, UI.label(d.substr(3), 13, UI.MUTED)]))
	var spacer := Control.new()
	spacer.size_flags_horizontal = SIZE_EXPAND_FILL
	status.add_child(spacer)
	status.add_child(UI.label("intervals.icu · in sync", 13, UI.MUTED))
	root.add_child(UI.margin(status, 24, 12))


func _rule() -> ColorRect:
	var r := ColorRect.new()
	r.color = UI.LINE
	r.custom_minimum_size.y = 1
	return r


func _button(text: String, on_press := Callable(), flat := false, fill := Color.TRANSPARENT) -> Button:
	var b := Button.new()
	b.text = text
	b.mouse_default_cursor_shape = CURSOR_POINTING_HAND
	if flat:
		var empty := UI.box(fill, Color.TRANSPARENT, 6, 0)
		empty.content_margin_left = 14
		empty.content_margin_right = 14
		empty.content_margin_top = 8
		empty.content_margin_bottom = 8
		b.add_theme_stylebox_override("normal", empty)
		if fill.a == 0:
			b.add_theme_color_override("font_color", UI.MUTED)
	elif fill.a > 0:
		for state in ["normal", "hover", "pressed"]:
			var sb := UI.box(fill.lightened(0.1) if state == "hover" else fill, Color.TRANSPARENT, 8, 0)
			sb.set_content_margin_all(12)
			b.add_theme_stylebox_override(state, sb)
		for c in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color"]:
			b.add_theme_color_override(c, UI.ON_ACCENT)
		b.add_theme_font_override("font", UI.fonts.SemiBold)
	if on_press.is_valid():
		b.pressed.connect(on_press)
	return b


func _top_bar() -> Control:
	var bar := UI.hbox(4)
	bar.add_child(UI.label("Coach   ", 16, UI.INK, "SemiBold"))
	bar.add_child(_button("Calendar", Callable(), true, UI.LINE))
	for n in ["Workouts", "Rider", "Devices", "Settings"]:
		bar.add_child(_button(n, Callable(), true))
	var spacer := Control.new()
	spacer.size_flags_horizontal = SIZE_EXPAND_FILL
	bar.add_child(spacer)
	bar.add_child(_button("‹", func(): scroll.scroll_vertical -= 700, true))
	month_label = UI.label("December 2026", 16, UI.INK, "Medium")
	month_label.custom_minimum_size.x = 140
	month_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	month_label.size_flags_vertical = SIZE_SHRINK_CENTER
	bar.add_child(month_label)
	bar.add_child(_button("›", func(): scroll.scroll_vertical += 700, true))
	bar.add_child(_button("Today", show_today))
	return UI.margin(bar, 24, 9)


func _calendar() -> Control:
	var column := UI.vbox(6)
	column.size_flags_horizontal = SIZE_EXPAND_FILL
	var head := UI.hbox(6)
	for d in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]:
		var l := UI.caps(d)
		l.size_flags_horizontal = SIZE_EXPAND_FILL
		l.custom_minimum_size.x = 10
		head.add_child(l)
	var wl := UI.caps("Week")
	wl.custom_minimum_size.x = 96
	head.add_child(wl)
	column.add_child(head)
	scroll = ScrollContainer.new()
	scroll.size_flags_vertical = SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var weeks := UI.vbox(6)
	weeks.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(weeks)
	column.add_child(scroll)
	var by_date := {}
	for e in entries:
		by_date.get_or_add(e.date, []).append(e)
	var monday := Time.get_unix_time_from_datetime_string("2026-11-23")
	var last := Time.get_unix_time_from_datetime_string("2027-04-04")
	while monday < last:
		var row := UI.hbox(6)
		var total := 0.0
		var load_sum := 0
		for i in 7:
			var date := Time.get_date_string_from_unix_time(monday + i * 86400)
			var today := date == TODAY
			var day := PanelContainer.new()
			day.add_theme_stylebox_override("panel", UI.box(Color("232c33") if today else Color("232427"),
				UI.ACCENT if today else UI.LINE, 8, 6))
			day.size_flags_horizontal = SIZE_EXPAND_FILL
			day.custom_minimum_size = Vector2(10, 158)
			var list := UI.vbox(6)
			var d := Time.get_date_dict_from_unix_time(monday + i * 86400)
			var num: String = str(d.day) if d.day != 1 else "1 " + MONTHS[d.month].left(3)
			var title := UI.label(num + ("   Today" if today else ""), 13, UI.ACCENT if today else UI.INK2, "SemiBold" if today else "Regular")
			list.add_child(title)
			for e in by_date.get(date, []):
				var card := SessionCard.new(e)
				card.opened.connect(open_popover.bind(e))
				list.add_child(card)
				total += e.duration_s
				load_sum += e.get("load", 0)
			day.add_child(list)
			row.add_child(day)
			if today:
				_today_row = row
		var summary := UI.vbox(4, [UI.label(UI.hours(total) if total > 0 else "", 15, UI.INK, "Medium"),
			UI.label("Load %d" % load_sum if load_sum > 0 else ("planned" if total > 0 else ""), 12, UI.MUTED)])
		summary.custom_minimum_size.x = 96
		row.add_child(summary)
		weeks.add_child(row)
		_weeks.append([row, monday])
		monday += 7 * 86400
	scroll.get_v_scroll_bar().value_changed.connect(_scrolled)
	return column


func _scrolled(value: float) -> void:
	for w in _weeks:
		if w[0].position.y + w[0].size.y / 2 > value:
			var d := Time.get_date_dict_from_unix_time(w[1] + 3 * 86400)
			month_label.text = "%s %d" % [MONTHS[d.month], d.year]
			return


func show_today() -> void:
	if _today_row:
		scroll.scroll_vertical = int(maxf(_today_row.position.y - 170.0, 0.0))


func _card(children: Array) -> PanelContainer:
	var p := PanelContainer.new()
	p.add_child(UI.vbox(12, children))
	return p


func _side() -> Control:
	var next: Dictionary = {}
	for e in entries:
		if not e.done and e.date >= TODAY:
			next = e
			break
	var ride := _button("Ride", func(): ride_requested.emit(), false, UI.ACCENT)
	var others := UI.hbox(10, [_button("Another workout"), _button("Free ride")])
	for b in others.get_children():
		b.size_flags_horizontal = SIZE_EXPAND_FILL
	var done := UI.label("●  Endurance done yesterday", 14, UI.GOOD)
	var session := _card([UI.caps("Next session · %s" % next.get("date", "")), done,
		UI.wrap(UI.label(next.get("name", ""), 22, UI.INK, "Medium")),
		UI.label("%s · estimated load 72" % UI.hours(next.get("duration_s", 0)), 14, UI.MUTED),
		Bars.new(next.get("bars", []), 64), ride, others])
	var ask := _button("Ask your coach…                                   →", open_chat)
	ask.alignment = HORIZONTAL_ALIGNMENT_LEFT
	ask.custom_minimum_size.y = 46
	var chips := HFlowContainer.new()
	chips.add_theme_constant_override("h_separation", 8)
	chips.add_theme_constant_override("v_separation", 8)
	for q in ["I can't ride on Friday", "How was last week?", "Plan a new goal"]:
		chips.add_child(_button(q, func(): open_chat(); send(q)))
	var coach := _card([UI.caps("Coach"),
		UI.wrap(UI.label("Monday's 3 × 10 went as planned and your heart rate stayed steady across the efforts, so Friday goes to 3 × 12.")),
		ask, chips])
	var goal := _card([UI.caps("Goal"), UI.label("Ronde van Vlaanderen 160 km", 16, UI.INK, "Medium"),
		UI.label("Sat 3 Apr 2027 · in 100 days", 14, UI.MUTED)])
	var column := UI.vbox(14, [session, coach, goal])
	column.custom_minimum_size.x = 360
	return column


func _chat() -> Control:
	var panel := PanelContainer.new()
	panel.add_theme_stylebox_override("panel", UI.box(UI.PANEL, UI.LINE, 10, 0))
	panel.custom_minimum_size.x = 400
	var close := _button("×", close_chat, true)
	close.add_theme_font_size_override("font_size", 20)
	var title := UI.label("Coach", 16, UI.INK, "Medium")
	title.size_flags_horizontal = SIZE_EXPAND_FILL
	_chat_scroll = ScrollContainer.new()
	_chat_scroll.size_flags_vertical = SIZE_EXPAND_FILL
	_chat_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_chat_list = UI.vbox(14)
	_chat_list.size_flags_horizontal = SIZE_EXPAND_FILL
	_chat_scroll.add_child(UI.margin(_chat_list, 18, 6))
	_chat_scroll.get_child(0).size_flags_horizontal = SIZE_EXPAND_FILL
	input = LineEdit.new()
	input.placeholder_text = "Ask your coach…"
	input.custom_minimum_size.y = 46
	input.size_flags_horizontal = SIZE_EXPAND_FILL
	input.text_submitted.connect(send)
	var go := _button("→", func(): send(input.text), false, UI.ACCENT)
	go.custom_minimum_size = Vector2(46, 46)
	panel.add_child(UI.vbox(0, [UI.margin(UI.hbox(8, [title, close]), 16, 8), _rule(), _chat_scroll,
		_rule(), UI.margin(UI.hbox(8, [input, go]), 12, 12)]))
	return panel


func open_chat() -> void:
	side.visible = false
	chat.visible = true
	input.grab_focus()


func close_chat() -> void:
	chat.visible = false
	side.visible = true


func _message(text: String, mine: bool) -> RichTextLabel:
	var r := RichTextLabel.new()
	r.bbcode_enabled = true
	r.fit_content = true
	r.selection_enabled = true
	r.scroll_active = false
	r.size_flags_horizontal = SIZE_EXPAND_FILL
	if mine:
		r.add_theme_stylebox_override("normal", UI.box(UI.LINE, Color.TRANSPARENT, 12, 10))
	r.text = text
	_chat_list.add_child(r)
	while _chat_list.get_child_count() > 8:
		var old := _chat_list.get_child(0)
		_chat_list.remove_child(old)
		old.queue_free()
	return r


func send(question: String) -> void:
	if question.strip_edges().is_empty() or app.chat_busy():
		return
	input.clear()
	_message(question.replace("[", "[lb]"), true)
	_answer = _message("[color=#9aa1ad]…[/color]", false)
	_answer_text = ""
	app.ask(question)


## The little Markdown a chat answer needs, as BBCode.
static func bbcode(md: String) -> String:
	var out := PackedStringArray()
	var listing := false
	for line in md.replace("[", "[lb]").split("\n"):
		var item := line.begins_with("- ")
		if item:
			line = line.substr(2)
		var parts := line.split("**")
		line = parts[0]
		for i in range(1, parts.size()):
			line += ("[b]" if i % 2 == 1 else "[/b]") + parts[i]
		if parts.size() % 2 == 0:
			line += "[/b]"
		if item and not listing:
			line = "[ul]" + line
		elif not item and listing:
			out[out.size() - 1] += "[/ul]"
		listing = item
		out.append(line)
	if listing:
		out[out.size() - 1] += "[/ul]"
	return "\n".join(out)


func _process(_delta: float) -> void:
	if not _answer:
		return
	var words: PackedStringArray = app.chat_words()
	if words.is_empty():
		return
	var bar := _chat_scroll.get_v_scroll_bar()
	var at_end := bar.value >= bar.max_value - bar.page - 30
	for w in words:
		_answer_text += w
	_answer.text = bbcode(_answer_text.strip_edges())
	if at_end:
		await get_tree().process_frame
		_chat_scroll.scroll_vertical = int(bar.max_value)


func open_popover(e: Dictionary) -> void:
	close_popover()
	popover = Control.new()
	popover.set_anchors_preset(PRESET_FULL_RECT)
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.65)
	dim.set_anchors_preset(PRESET_FULL_RECT)
	dim.gui_input.connect(func(ev):
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			close_popover())
	popover.add_child(dim)
	var centre := CenterContainer.new()
	centre.set_anchors_preset(PRESET_FULL_RECT)
	centre.mouse_filter = MOUSE_FILTER_IGNORE
	popover.add_child(centre)
	var panel := PanelContainer.new()
	panel.add_theme_stylebox_override("panel", UI.box(UI.PANEL, Color("3b4252"), 12, 24))
	panel.custom_minimum_size.x = 760
	var close := _button("Esc  ×", close_popover, true)
	var title := UI.label(e.name, 22, UI.INK, "Medium")
	title.size_flags_horizontal = SIZE_EXPAND_FILL
	var stats := GridContainer.new()
	stats.columns = 5
	stats.add_theme_constant_override("h_separation", 36)
	var values := [["Duration", UI.hours(e.duration_s)]]
	if e.done:
		values += [["Distance", "%d km" % e.km], ["Normalised power", "%d W" % e.np], ["Average heart rate", "%d bpm" % e.hr], ["Load", str(e.load)]]
	for v in values:
		stats.add_child(UI.vbox(2, [UI.label(v[0], 12, UI.MUTED), UI.label(v[1], 22)]))
	panel.add_child(UI.vbox(20, [UI.hbox(16, [title, close]),
		UI.label("%s · %s" % [e.date, "done" if e.done else "planned"], 14, UI.MUTED), stats,
		Bars.new(e.bars, 160), UI.hbox(10, [_button("Ask the coach about this session", func(): close_popover(); open_chat())])]))
	centre.add_child(panel)
	add_child(popover)
	close.grab_focus()


func close_popover() -> void:
	if popover:
		popover.queue_free()
		popover = null


func _input(event: InputEvent) -> void:
	if not is_visible_in_tree() or not event.is_action_pressed("ui_cancel"):
		return
	if popover:
		close_popover()
		get_viewport().set_input_as_handled()
	elif chat.visible:
		close_chat()
		get_viewport().set_input_as_handled()
