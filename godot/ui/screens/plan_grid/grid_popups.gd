extends RefCounted
## The pop-ups of the grid: what a "+" offers, another workout or another day for
## a session, and the name of a phase. Each closes once the core has done it; a
## refusal is said in it.

const WorkoutList := preload("res://ui/screens/plan_grid/workout_list.gd")

const WIDTH := 320.0
const LIST_HIGH := 190.0


class Base extends VBoxContainer:
	var core: CoreProxy
	var shell: Shell
	var plan: String
	var _problem: Label

	func _init(in_shell: Shell, of_plan: String) -> void:
		shell = in_shell
		core = in_shell.core
		plan = of_plan
		add_theme_constant_override("separation", 10)

	## Sends one change; the pop-up closes if the core took it.
	func send(change: Variant) -> void:
		var result: Dictionary = await core.send({"edit_plan": {"id": plan, "change": change}})
		if not is_inside_tree():
			return
		if result.get("ok", false):
			shell.close_popover()
			return
		var failure: Dictionary = result.get("failure", {})
		if _problem == null:
			_problem = UI.paragraph("", "Small", 1.35)
			_problem.name = "Problem"
			_problem.add_theme_color_override("font_color", Tokens.c("warning"))
			add_child(_problem)
		_problem.text = str(failure.get("message", "The core refused the command."))

	func title(text: String) -> void:
		var label := UI.paragraph(text, "Subtitle", 1.25)
		label.name = "Title"
		add_child(label)


## A workout, a ride without one, or an FTP test on an empty day.
class Add extends Base:
	var _week: int
	var _day: Dictionary
	var _body := UI.vbox(8)
	var _kinds := MarginContainer.new()

	func _init(in_shell: Shell, of_plan: String, week: int, day: Dictionary) -> void:
		super(in_shell, of_plan)
		_week = week
		_day = day
		title(str(day.add_text))
		add_child(_kinds)
		add_child(_body)
		show_kind("workout")

	func show_kind(kind: String) -> void:
		UI.clear(_kinds)
		var kinds := Segmented.new([["workout", "Workout"], ["plain", "No workout"], ["test", "FTP test"]],
			kind, Tokens.BAR_BUTTON)
		kinds.name = "Kinds"
		kinds.chosen.connect(show_kind)
		_kinds.add_child(kinds)
		UI.clear(_body)
		match kind:
			"workout":
				var list := WorkoutList.new(core.object("library").get("workouts", []), false)
				list.chosen.connect(func(id: String) -> void: _add({"workout": id}))
				list.scroll.custom_minimum_size.y = LIST_HIGH
				_body.add_child(list)
				_focus(list.find_child("Search", true, false) as Control)
			"plain":
				var title_field := _field("Title", "Ride")
				title_field.name = "TitleField"
				var length_field := _field("Length", "")
				length_field.name = "LengthField"
				length_field.placeholder_text = "2 h 30"
				var make := func(_text := "") -> void:
					_add({"plain": {"title": title_field.text, "length": length_field.text}})
				title_field.text_submitted.connect(make)
				length_field.text_submitted.connect(make)
				_confirm(make)
				_focus(length_field)
			"test":
				_focus(_confirm(func() -> void: _add({"test": "ftp"})))

	func _add(what: Dictionary) -> void:
		send({"add": {"week": _week, "weekday": _day.weekday, "session": what}})

	func _field(label: String, value: String) -> LineEdit:
		var field := LineEdit.new()
		field.text = value
		field.custom_minimum_size.y = Tokens.TARGET
		field.set_meta("focus_key", label)
		_body.add_child(UI.vbox(4, [UI.label(label, "SmallMuted"), field]))
		return field

	func _confirm(press: Callable) -> Button:
		var button := UI.button("Add", "Primary", func() -> void: press.call(), Tokens.BAR_BUTTON)
		button.name = "AddIt"
		_body.add_child(UI.hbox(0, [UI.spacer(), button]))
		return button

	func _focus(control: Control) -> void:
		var take := func() -> void:
			if is_instance_valid(control) and control.is_inside_tree():
				control.grab_focus()
		take.call_deferred()


## Another workout for a session.
class Change extends Base:
	func _init(in_shell: Shell, of_plan: String, session: Dictionary) -> void:
		super(in_shell, of_plan)
		title("The workout of %s" % session.title)
		var list := WorkoutList.new(core.object("library").get("workouts", []), false)
		list.chosen.connect(func(id: String) -> void:
			send({"set_workout": {"session": str(session.id), "workout": id}}))
		list.scroll.custom_minimum_size.y = LIST_HIGH + 40.0
		add_child(list)
		var search := list.find_child("Search", true, false) as Control
		search.ready.connect(search.grab_focus)


## Another day for a session: the keyboard's way of dragging it.
class Move extends Base:
	func _init(in_shell: Shell, of_plan: String, session: Dictionary, weeks: Array, week: int,
			weekday: String) -> void:
		super(in_shell, of_plan)
		title("Move %s" % session.title)
		var week_list := OptionButton.new()
		week_list.name = "Week"
		for one: Dictionary in weeks:
			week_list.add_item(str(one.label))
		week_list.selected = week - 1
		var day_list := OptionButton.new()
		day_list.name = "Weekday"
		for one: Dictionary in weeks[0].days:
			day_list.add_item(str(one.weekday_text))
			if one.weekday == weekday:
				day_list.selected = day_list.item_count - 1
		add_child(UI.hbox(8, [UI.expand(week_list), UI.expand(day_list)]))
		var move := UI.button("Move", "Primary", func() -> void:
			send({"move": {"session": str(session.id), "week": week_list.selected + 1,
				"weekday": weeks[0].days[day_list.selected].weekday}}), Tokens.BAR_BUTTON)
		move.name = "MoveIt"
		add_child(UI.hbox(0, [UI.spacer(), move]))
		week_list.ready.connect(week_list.grab_focus)


## The name of the phase of some weeks.
class Phase extends Base:
	## The last week that is to be named has been chosen.
	signal reaches(last_week: int)

	func _init(in_shell: Shell, of_plan: String, weeks: Array, first: int) -> void:
		super(in_shell, of_plan)
		var phase: Variant = weeks[first - 1].phase
		var last: int = first if phase == null else int(phase.last_week)
		title("From week %d" % first)
		var last_list := OptionButton.new()
		last_list.name = "LastWeek"
		for week in range(first, weeks.size() + 1):
			last_list.add_item("to week %d" % week)
		last_list.selected = last - first
		last_list.item_selected.connect(func(i: int) -> void: reaches.emit(first + i))
		add_child(last_list)
		var name_field := _field("Name of the phase", "" if phase == null else str(phase.name))
		name_field.name = "PhaseName"
		var notes := _field("What it is for (optional)", "" if phase == null else str(phase.notes))
		var name_them := func(_text := "") -> void:
			send({"name_phase": {"first_week": first, "last_week": first + last_list.selected,
				"name": name_field.text, "notes": notes.text}})
		name_field.text_submitted.connect(name_them)
		notes.text_submitted.connect(name_them)
		var yes := UI.button("Name them", "Primary", func() -> void: name_them.call(), Tokens.BAR_BUTTON)
		yes.name = "NameThem"
		add_child(UI.hbox(8, [UI.spacer(), yes]))
		name_field.ready.connect(name_field.grab_focus)

	func _field(label: String, value: String) -> LineEdit:
		var field := LineEdit.new()
		field.text = value
		field.custom_minimum_size.y = Tokens.TARGET
		field.set_meta("focus_key", label)
		add_child(UI.vbox(4, [UI.label(label, "SmallMuted"), field]))
		return field
