extends Screen
## The page the app opens on: today's session or the ways into a ride, the week,
## the goals, the rider's fitness and the coach's word. The core says which of them
## leads (`layout`); the coach's pane is the shell's.

const Parts := preload("res://ui/screens/home/home_parts.gd")
const Capped := preload("res://ui/screens/home/capped.gd")
const TodayCard := preload("res://ui/screens/home/today_card.gd")
const TodayStrip := preload("res://ui/screens/home/today_strip.gd")
const FitnessCard := preload("res://ui/screens/home/fitness_card.gd")
const DayPopup := preload("res://ui/components/day_popup.gd")
const QuickTile := preload("res://ui/screens/home/quick_tile.gd")
const WeekStripView := preload("res://ui/screens/home/week_strip.gd")
const CoachRow := preload("res://ui/screens/home/coach_row.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")

const SIDE_WIDTH := 360
## Below this height of the page the pictures give their room.
const SHORT := 600.0
## Below this height a day with nothing planned says its goals in the heading,
## so that the pictures of the ways into a ride keep their height.
const LOW := 760.0
## From this height a day with a session has room for large ways into a ride.
const TALL := 900.0
## The height of the week's days beside the fitness card in a taller window.
const TALL_DAY := 150.0

var _drag: DragMove


func watched() -> Array[String]:
	return ["home", "fitness", "proposals", "system"]


func layout_key() -> String:
	# By the window: a layout wider than it would keep the page that wide, and so
	# keep itself.
	var room := minf(column_width(), shell.size.x)
	var width := "wide" if room >= Tokens.NARROW else ("middle" if room >= Tokens.ONE_COLUMN else "narrow")
	var high := " short" if size.y < SHORT else (" low" if size.y < LOW else "")
	return width + high + (" tall" if size.y >= TALL else "")


func _ready() -> void:
	super()
	shell.chat.word_changed.connect(queue_refresh)


func page_width() -> String:
	return "broad"


func page_height() -> float:
	return Tokens.PAGE_TALL


func compose() -> Control:
	var home := CoreTypes.home(core)
	if home == null or home.layout == null:
		return UI.margin(UI.label("Loading…", "Muted"), 24, 24)
	# Where there is room, the page's pictures take it.
	_drag = DragMove.new(shell)
	var content := UI.expand_down(UI.margin(_page(home), 24, 12, 24, 10))
	var page := UI.scroll(UI.expand_down(_drag.over(content)))
	page.set_meta("scroll_key", "home")
	return page


func _page(home: CoreTypes.HomeState) -> Control:
	var page := UI.vbox(10)
	page.size_flags_vertical = Control.SIZE_EXPAND_FILL
	match str(home.layout):
		CoreTypes.HomeLayout.FIRST_START:
			page.add_child(_heading(home, true))
			page.add_child(_steps(home))
			page.add_child(UI.caps("Ride"))
			page.add_child(_tiles(home, true))
		CoreTypes.HomeLayout.TODAY:
			# The fitness card takes the room of the goals in a low window.
			var above := _is_low() and not home.goals.is_empty()
			page.add_child(_heading_with_goals(home) if above else _heading(home, false))
			page.add_child(Capped.new(_today(home, not above)))
			# A taller window has the room for large ways into a ride.
			page.add_child(_tiles(home, size.y >= TALL))
			page.add_child(_week(home, false))
		CoreTypes.HomeLayout.REST:
			_rest(page, home)
		_:
			page.add_child(_heading(home, false))
			page.add_child(_tiles(home, true, _has_chart() and _is_low()))
			page.add_child(_lines(home))
			page.add_child(_week(home, true))
	page.add_child(_coach(home))
	return page


func _heading(home: CoreTypes.HomeState, below: bool) -> Control:
	var title := UI.label(home.heading_text, "H2")
	var line: Label = null
	if home.line_text != null:
		line = Parts.line(home.line_text, "Muted")
		line.tooltip_text = home.line_text
	if below:
		return UI.vbox(0, [title, line])
	if line:
		Parts.bottom(line)
	return UI.hbox(14, [title, line])


# Today, with the goals and the fitness card beside it or under it.

func _today(home: CoreTypes.HomeState, with_goals: bool) -> Control:
	var high := 30.0 if _is_short() else 50.0
	var card := TodayCard.new(home.today, high, not _is_wide())
	card.wanted.connect(carry)
	var goals := _goals(home) if with_goals else null
	var fitness := _fitness()
	var top: Control
	if goals == null and fitness == null:
		top = card
	elif _is_wide():
		if fitness:
			UI.expand_down(fitness)
		var side := UI.vbox(10, [goals, fitness])
		side.custom_minimum_size.x = SIDE_WIDTH
		top = UI.hbox(12, [UI.expand(card), side])
	else:
		var under := UI.hbox(12)
		for part: Control in [goals, fitness]:
			if part:
				under.add_child(UI.expand(part))
		top = UI.vbox(10, [card, under])
	UI.expand_down(top)
	return top


## The goal of every plan that is followed, the nearest first; each opens its
## plan.
func _goals(home: CoreTypes.HomeState) -> Control:
	var goals := home.goals
	if goals.is_empty():
		return null
	var all := _all_plans()
	var head := UI.caps(home.goals_title_text)
	head.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var parts: Array = [UI.hbox(10, [UI.expand(head), all])]
	for goal in goals:
		var words := UI.vbox(0, [UI.paragraph(goal.name, "Subtitle", 1.3),
			UI.paragraph("%s · %s" % [goal.goal_date_text, goal.days_to_goal_text], "Muted")])
		parts.append(_goal_button(goal, words))
	return UI.card("", parts, 6)


func _all_plans() -> Button:
	var all := UI.button("All plans", "Link", func() -> void: shell.go("plans"), 24)
	all.set_meta("focus_key", "all plans")
	return all


func _goal_button(goal: CoreTypes.GoalLine, words: Control) -> Pressable:
	var button := Pressable.new(words, 0, 1)
	if goal.plan_text != null:
		button.tooltip_text = goal.plan_text
	button.name = "Goal " + goal.plan
	button.set_meta("focus_key", "goal " + goal.plan)
	var command: Variant = goal.open.command
	button.pressed.connect(func() -> void: shell.go("plan", {"open": command}))
	return button


## The rider's fitness, which opens the full chart; null before the core has
## told it.
func _fitness() -> Control:
	var state := CoreTypes.fitness(core)
	if state == null:
		return null
	var card := FitnessCard.new(state.card)
	card.wanted.connect(shell.open_fitness)
	return card


# A day with nothing planned.

## Today in a line, the ways into a ride large, then the goals, the week and the
## fitness card. In a wide window the card is as high as the goals and the week
## together, and stands beside both.
func _rest(page: VBoxContainer, home: CoreTypes.HomeState) -> void:
	var has_chart := _has_chart()
	var in_heading := _is_low() and not has_chart and not home.goals.is_empty()
	page.add_child(_heading_with_goals(home) if in_heading else _heading(home, false))
	if home.today != null:
		page.add_child(TodayStrip.new(home.today, home.tomorrow))
	# Beside the chart a low window has less for the pictures: they give their room.
	page.add_child(_tiles(home, true, has_chart and _is_low()))
	var goals: Control = null if in_heading else _goals_line(home)
	# Narrow, the card goes with the week (`_week` below).
	var fitness := _fitness() if _is_wide() else null
	if fitness:
		# A low window has no line to spare; a taller one gives the card its room
		# through higher days, rather than through larger pictures.
		var high := _day_high(false) if _is_low() else TALL_DAY
		var left := UI.vbox(8 if _is_low() else 10, [goals, _week_strip(home, high)])
		fitness.custom_minimum_size.x = FitnessCard.WIDTH
		page.add_child(UI.hbox(12, [UI.expand(left), fitness]))
		return
	if goals:
		page.add_child(goals)
	page.add_child(_week(home, true, _day_high(false)))


## The heading of a low window: every goal in its line, and the way to the plans.
func _heading_with_goals(home: CoreTypes.HomeState) -> Control:
	var words: Variant = home.goals_line_text
	if words == null:
		words = home.line_text
	var line: Label = null
	if words != null:
		line = Parts.line(str(words), "Muted")
		line.tooltip_text = str(words)
		line.mouse_filter = Control.MOUSE_FILTER_PASS
		Parts.bottom(line)
	var row := UI.hbox(14, [UI.label(home.heading_text, "H2"), line])
	if line == null:
		row.add_child(UI.spacer())
	row.add_child(Parts.bottom(_all_plans()))
	return row


## The goals in one line, each opening its plan.
func _goals_line(home: CoreTypes.HomeState) -> Control:
	if home.goals.is_empty():
		return null
	var row := UI.flow(14 if _is_low() else 32)
	for goal in home.goals:
		# A low window has one line for it; a taller one says the date under the name.
		var words: Control
		if _is_low():
			words = UI.hbox(8, [UI.label(goal.name), UI.label(goal.days_to_goal_text, "Muted")])
		else:
			words = UI.vbox(0, [UI.label(goal.name),
				UI.label("%s · %s" % [goal.goal_date_text, goal.days_to_goal_text], "Muted")])
		row.add_child(_goal_button(goal, words))
	var head := Parts.middle(UI.caps(home.goals_title_text))
	return UI.panel("HomeLine", UI.hbox(14, [head, UI.expand(Parts.middle(row)), Parts.middle(_all_plans())]))


# The ways into a ride.

func _tiles(home: CoreTypes.HomeState, large: bool, tight := false) -> Control:
	var row := BoxContainer.new()
	row.vertical = layout_key().begins_with("narrow")
	row.add_theme_constant_override("separation", 12)
	for start in home.quick_starts:
		var tile := QuickTile.new(start, large, 80.0 if _is_short() or tight else 120.0)
		tile.wanted.connect(carry)
		row.add_child(UI.expand(tile))
	if large:
		UI.expand_down(row)
	return row


## That no plan is followed, with the ways to one, and the FTP with its test.
func _lines(home: CoreTypes.HomeState) -> Control:
	var row := BoxContainer.new()
	row.vertical = layout_key().begins_with("narrow")
	row.add_theme_constant_override("separation", 12)
	if home.no_plan_text != null:
		var ask := UI.button("Ask the coach for a plan", "", ask_for_plan, Tokens.BAR_BUTTON)
		var system := core.object("system")
		var no_coach := UI.has_no_coach(system)
		UI.asks_coach(ask, system)
		var plans := UI.button("Plans", "" if no_coach else "Quiet", func() -> void: shell.go("plans"),
			Tokens.BAR_BUTTON)
		var words := Parts.line(home.no_plan_text, "Muted")
		words.tooltip_text = home.no_plan_text
		words.mouse_filter = Control.MOUSE_FILTER_PASS
		var ways: Array = [plans, ask] if no_coach else [ask, plans]
		row.add_child(UI.expand(UI.panel("HomeLine", UI.hbox(10, [Parts.middle(words)] + ways)), 2.0))
	var ftp := home.ftp
	if ftp != null:
		var test := Parts.offer_button(ftp.offer, carry, "ftp test", Tokens.BAR_BUTTON)
		var words := Parts.line(ftp.text, "Muted")
		row.add_child(UI.expand(UI.panel("HomeLine", UI.hbox(10, [Parts.middle(words), test]))))
	return row


# The week, and where today is not in the lead the fitness card beside it.

func _day_high(with_card: bool) -> float:
	return 76.0 if _is_short() else (92.0 if with_card else 100.0)


func _week_strip(home: CoreTypes.HomeState, high: float) -> Control:
	var strip := WeekStripView.new(home.week, high, _drag)
	strip.ride_wanted.connect(open_ride)
	strip.planned_wanted.connect(func(card: Dictionary) -> void: PlannedPopup.open(shell, card))
	strip.day_wanted.connect(func(heading: String, cards: Array, entries: Array) -> void:
		DayPopup.open(shell, core, heading, cards, entries))
	return strip


func _week(home: CoreTypes.HomeState, with_card: bool, high := 0.0) -> Control:
	var strip := _week_strip(home, high if high > 0.0 else _day_high(with_card))
	var fitness := _fitness() if with_card else null
	if fitness == null:
		return strip
	if _is_wide():
		fitness.custom_minimum_size.x = FitnessCard.WIDTH
		return UI.hbox(12, [UI.expand(strip), fitness])
	return UI.vbox(10, [strip, fitness])


func _coach(home: CoreTypes.HomeState) -> Control:
	var row := CoachRow.new(home.coach, shell.chat, not _is_wide(),
		not UI.has_no_coach(core.object("system")))
	# What he has proposed is read and answered with or without him.
	row.opened.connect(func() -> void:
		if UI.has_no_coach(core.object("system")) and home.coach.proposals_text != null:
			shell.toggle_coach(true)
		else:
			shell.ask_coach())
	row.install_wanted.connect(func() -> void: shell.show_coach_settings())
	row.wanted.connect(carry)
	return row


# A first start.

func _steps(home: CoreTypes.HomeState) -> Control:
	var row := BoxContainer.new()
	row.vertical = not _is_wide()
	row.add_theme_constant_override("separation", 12)
	for step in home.steps:
		row.add_child(UI.expand(_step(step)))
	return row


func _step(step: CoreTypes.FirstStep) -> Control:
	var state := UI.hbox(8, [DeviceStatus.dot_of("connected" if step.is_done else null),
		Parts.line(step.state_text, "Small")])
	var words := UI.vbox(2, [Parts.line(step.title, "Subtitle"), state,
		UI.paragraph(step.about_text, "SmallMuted", 1.3)])
	var button := UI.button(step.label, "Primary" if step.is_advised else "",
		func() -> void: _take(step))
	button.custom_minimum_size.x = 100
	button.set_meta("focus_key", "step " + step.kind)
	var panel := UI.panel("HomeTileLead" if step.is_advised else "HomeTile",
		UI.hbox(12, [UI.expand(words), Parts.middle(button)]))
	panel.name = "Step " + step.kind
	return panel


## The button of a step: its page, or its offer.
func _take(step: CoreTypes.FirstStep) -> void:
	match step.kind:
		CoreTypes.StepKind.TRAINER:
			shell.go("devices")
		CoreTypes.StepKind.RIDER:
			shell.go("rider")
		_:
			carry(step.offer)


func _is_wide() -> bool:
	return layout_key().begins_with("wide")


func _is_short() -> bool:
	return size.y < SHORT


func _is_low() -> bool:
	return size.y < LOW


func _has_chart() -> bool:
	var state := CoreTypes.fitness(core)
	return state != null and state.card.curve != null


## Does what an offer of the page says: a ride is chosen and its page shown, a
## ride is opened, a page is gone to.
func carry(offer: CoreTypes.Offer) -> void:
	var command: Variant = offer.command
	match offer.action:
		CoreTypes.Action.CHOOSE_WORKOUT:
			shell.go("workouts")
		CoreTypes.Action.CHANGE_PLACE, CoreTypes.Action.NEW_RACE:
			shell.prepare(command, {"picker": true})
		CoreTypes.Action.RIDE, CoreTypes.Action.RIDE_FREE, CoreTypes.Action.RIDE_RACE, \
				CoreTypes.Action.RIDE_TEST:
			shell.prepare(command)
		CoreTypes.Action.OPEN:
			open_ride(str(command.open_ride.id))
		_:
			shell.carry_out(command)


func open_ride(id: String) -> void:
	RidePopup.open(shell, core, id)


func ask_for_plan() -> void:
	shell.ask_coach()
