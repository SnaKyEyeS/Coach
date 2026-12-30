extends VBoxContainer
## What a new plan is asked for: its name, how many weeks it has, and a goal and
## its day if there is one. The core makes it; `made` says which it is.

signal made(id: String)
## Given up.
signal done

const WIDTH := 440.0
## What the stepper goes to; the core says what a plan may have.
const MOST_WEEKS := 104

var _core: CoreProxy
var _weeks := 8
## How often the fields have changed: a refusal of what no longer stands in them
## is not said.
var _changes := 0
var _problem := UI.paragraph("", "Small", 1.35)


func _init(core: CoreProxy) -> void:
	_core = core
	add_theme_constant_override("separation", 10)
	add_child(UI.label("New plan", "Title"))
	var name_field := _field("PlanName", "")
	_labelled("Name", name_field)
	var length := Stepper.new("weeks", str(_weeks), "new plan weeks", "weeks", false)
	length.name = "Length"
	var shown := length.find_child("Value", true, false) as Label
	length.stepped.connect(func(direction: int) -> void:
		_problem.visible = false
		_changes += 1
		_weeks = clampi(_weeks + direction, 1, MOST_WEEKS)
		shown.text = str(_weeks))
	length.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	_labelled("Length", length)
	var goal := _field("Goal", "Name of the event")
	var day := _field("GoalDate", "Day month year")
	day.custom_minimum_size.x = 130
	add_child(UI.hbox(10, [UI.expand(UI.vbox(4, [UI.label("Goal (optional)", "SmallMuted"), goal])),
		UI.vbox(4, [UI.label("Its date", "SmallMuted"), day])]))
	_problem.name = "Problem"
	_problem.add_theme_color_override("font_color", Tokens.c("warning"))
	_problem.visible = false
	add_child(_problem)
	var make := func(_text := "") -> void:
		if _is_filled(name_field.text, goal.text, day.text):
			_create(name_field.text, goal.text, day.text)
	var create := UI.button("Create", "Primary", func() -> void: make.call(), Tokens.TARGET_LARGE)
	create.name = "Create"
	var cancel := UI.button("Cancel", "", func() -> void: done.emit(), Tokens.TARGET_LARGE)
	add_child(UI.hbox(8, [UI.spacer(), cancel, create]))
	# A refusal was of what stood in the fields: it goes as soon as one changes.
	var changed := func(_text := "") -> void:
		_problem.visible = false
		_changes += 1
		create.disabled = not _is_filled(name_field.text, goal.text, day.text)
	for field: LineEdit in [name_field, goal, day]:
		field.text_changed.connect(changed)
		field.text_submitted.connect(make)
	changed.call()
	name_field.ready.connect(name_field.grab_focus)


## Whether what must be filled is: the name, and the goal of a date.
static func _is_filled(plan_name: String, goal: String, day: String) -> bool:
	return not plan_name.strip_edges().is_empty() \
		and (day.strip_edges().is_empty() or not goal.strip_edges().is_empty())


func _field(named: String, placeholder: String) -> LineEdit:
	var field := LineEdit.new()
	field.name = named
	field.placeholder_text = placeholder
	field.custom_minimum_size.y = Tokens.TARGET
	field.set_meta("focus_key", named)
	return field


func _labelled(label: String, control: Control) -> void:
	add_child(UI.vbox(4, [UI.label(label, "SmallMuted"), control]))


func _create(plan_name: String, goal: String, day: String) -> void:
	var asked := _changes
	var result: Dictionary = await _core.send({"create_plan": {"name": plan_name, "weeks": _weeks,
		"goal": goal, "goal_date": day}})
	if not is_inside_tree():
		return
	var answer: Variant = result.get("answer")
	if result.get("ok", false) and answer is Dictionary and answer.has("made_plan"):
		made.emit(str(answer.made_plan))
		return
	if asked != _changes:
		return
	var failure: Dictionary = result.get("failure", {})
	_problem.text = str(failure.get("message", "The plan could not be made."))
	_problem.visible = true
