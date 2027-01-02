class_name FitnessDialog
extends Popover
## The full fitness chart over the page: today's figures, the chart over the
## period chosen, and what it takes for granted. The period is chosen for as long
## as the chart is open.

const Plot := preload("res://ui/components/fitness_plot.gd")
const LineKey := preload("res://ui/components/line_key.gd")

const WIDE := 1180.0
## The room of the window that everything but the plot takes, about, and the
## heights the plot keeps within.
const AROUND := 355.0
const PLOT_LOW := 260.0
const PLOT_HIGH := 540.0

var _shell: Shell
var _head := VBoxContainer.new()
var _body := VBoxContainer.new()
var _period := -1


func _init(shell: Shell) -> void:
	_shell = shell
	_body.add_theme_constant_override("separation", 10)
	super(_body, WIDE)
	steady()
	set_head(_head)
	name = "Fitness"
	# In another window there are other sizes.
	resized.connect(_make)
	_make()


func _ready() -> void:
	super()
	_shell.core.changed.connect(_on_changed)
	closed.connect(func() -> void: _shell.core.changed.disconnect(_on_changed))


func _on_changed(area: String) -> void:
	if area == "fitness" and not is_queued_for_deletion():
		_make()


func _make() -> void:
	var state := CoreTypes.fitness(_shell.core)
	var chart: CoreTypes.FitnessChart = null if state == null else state.chart
	if chart == null:
		if is_inside_tree():
			close_requested.emit.call_deferred()
		return
	if _period < 0:
		_period = chart.usual_period
	var held: KeptFocus.Held = KeptFocus.hold(self) if is_inside_tree() else null
	UI.clear(_head)
	UI.clear(_body)
	_head.add_child(_heading(chart))
	_body.add_child(_figures(chart))
	var keys := UI.hbox(18, [LineKey.new(chart.fitness_label, Tokens.c("accent")),
		LineKey.new(chart.fatigue_label, Tokens.c("muted"))])
	var ahead := chart.forecast
	if ahead != null:
		keys.add_child(LineKey.new(ahead.ahead_legend_text, Tokens.c("muted"), true))
	_body.add_child(keys)
	var window := size.y if size.y > 0.0 else _shell.size.y
	_body.add_child(Plot.new(chart, _period, clampf(window - AROUND, PLOT_LOW, PLOT_HIGH)))
	if ahead != null:
		_body.add_child(_quiet("Ahead", ahead.note_text))
	var note: Variant = chart.periods[_period].note_text
	if note != null:
		_body.add_child(_quiet("Note", str(note)))
	_body.add_child(UI.paragraph(chart.about_text, "SmallMuted", 1.35))
	if held and not KeptFocus.give_back(self, held):
		_panel.grab_focus()


func _quiet(named: String, text: String) -> Label:
	var line := UI.paragraph(text, "TinyMuted", 1.3)
	line.name = named
	return line


func _heading(chart: CoreTypes.FitnessChart) -> Control:
	var close := SignButton.cross("Close", func() -> void: close_requested.emit())
	var words := UI.vbox(0, [UI.level(UI.label(chart.title_text, "Title"), close),
		UI.label(chart.heading_text, "SmallMuted")])
	var options: Array = []
	for i in chart.periods.size():
		options.append([str(i), chart.periods[i].label])
	var periods := Segmented.new(options, str(_period), Tokens.BAR_BUTTON)
	periods.name = "Periods"
	periods.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	periods.chosen.connect(func(value: String) -> void:
		_period = int(value)
		# Not while the button is still being pressed.
		_make.call_deferred())
	for button: Button in periods.find_children("*", "Button", true, false):
		button.set_meta("focus_key", "period " + str(button.get_meta("value")))
	close.set_meta("focus_key", "fitness close")
	var at_end := UI.hbox(16, [periods, close])
	at_end.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return UI.margin(UI.hbox(16, [UI.expand(words), at_end]), 10, 4)


func _figures(chart: CoreTypes.FitnessChart) -> Control:
	var row := UI.hbox(48)
	for figure in chart.figures:
		var caption := UI.label(figure.note_text, "SmallMuted")
		if figure.colour != null:
			caption.add_theme_color_override("font_color", Tokens.c(figure.colour))
		row.add_child(UI.vbox(0, [UI.label(figure.label, "TinyMuted"),
			UI.label(figure.value_text, "H2"), caption]))
	return UI.margin(row, 10, 0)
