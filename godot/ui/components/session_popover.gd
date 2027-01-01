extends VBoxContainer
## The basic data of a past session: its figures, power and heart rate, the
## efforts.

signal close_wanted
## An offer's command, to be sent as it is.
signal command_wanted(command: Variant)
signal coach_wanted
## A new name to give, with who hears why it is refused ("" where it is taken).
signal name_wanted(command: Variant, answered: Callable)
## A command of the chat's beside the coach's look at the ride.
signal coach_command(command: Dictionary)
## A page to be opened in the browser.
signal open_wanted(url: String)
## Nothing is being typed or asked any longer, and the ride has been said anew
## meanwhile: the content can be made again.
signal freed_up
## The command of an offer that chooses the ride again, for the page before a ride.
signal again_wanted(command: Variant)

const Self := preload("res://ui/components/session_popover.gd")
const RaceCard := preload("res://ui/screens/ride/race_card.gd")

## The chart's height follows the window's, between these: what is left over
## OTHERS is the chart's, so that the rating is reached in a low window.
const CHART_LOWEST := 90.0
const CHART_HIGHEST := 200.0
const OTHERS := 630.0
## Where the window is this wide (design pixels), a race's pop-up is wide, its
## card across it, and what follows stands in two columns, so that everybody and
## the ride are seen at once: what was ridden on the left, what is asked of the
## rider on the right. What is then above, below and beside the chart, and how
## wide the pop-up is.
const TWO_COLUMNS_FROM := 1100.0
const OTHERS_TWO_COLUMNS := 590.0
const TWO_COLUMNS_WIDE := 1240.0
const RIGHT_WIDTH := 340.0
## The figures shown here, by their keys; their names and order are the core's.
const SHOWN := ["duration", "distance", "average_power", "normalized_power", "intensity", "load",
	"work", "cadence", "average_heart_rate", "max_heart_rate"]
## The service rows' width, as at the foot of the summary.
const SERVICES_WIDE := 470.0
## How far the letters stand from the edge of the field for the name.
const NAME_PAD := 8

## What the rider says of the ride; none if the core offers nothing.
var _rating: RideRating
## The chart's plot; none for a ride without power.
var _plot: Control
## A race's two columns; none for another ride.
var _columns: BoxContainer
var _right: Control
## The ride's own menu, and its name as a field while he renames it.
var _more: RideMore
var _name: TextField
## The ride was said anew while he was in the middle of something here.
var _is_stale := false


## The world a saved ride was ridden in, "" for none.
static func world_of(ride: Dictionary) -> String:
	var annotations: Variant = ride.get("annotations")
	return Format.text(annotations, "world") if annotations is Dictionary else ""


static func popover(review: Dictionary, id: String) -> Popover:
	var layer := Popover.new(content(review, id))
	layer.set_meta("ride", id)
	# A note that is typed and not yet given goes before the ride is let go.
	layer.closed.connect(func() -> void:
		var body := layer.find_child("Session", true, false) as Self
		if body and body._name and body._name.visible:
			body._name.commit()
		if body and body._rating:
			body._rating.give())
	return layer


## Fills the pop-up anew from the area; not while he renames the ride or is asked
## whether to delete it, which would be gone with what was there: then later
## (`freed_up`).
static func renew(layer: Popover, review: Dictionary) -> void:
	var body := layer.find_child("Session", true, false) as Self
	if body and body._is_busy():
		body._is_stale = true
		return
	layer.set_content(content(review, layer.get_meta("ride")))


func _is_busy() -> bool:
	return (_name != null and _name.visible) or (_more != null and _more.is_open())


func _free_up() -> void:
	if _is_stale and not _is_busy():
		_is_stale = false
		freed_up.emit()


static func content(review: Dictionary, id: String) -> Control:
	var open: Variant = review.get("open")
	if not open or str(open.id) != id:
		var waiting := UI.label("Loading the ride…", "Muted")
		waiting.custom_minimum_size.y = 120
		return waiting
	var body: Control = Self.new(open)
	body.name = "Session"
	return body


func _init(ride: Dictionary) -> void:
	add_theme_constant_override("separation", 20)
	add_child(_head(ride))
	var ridden := self as VBoxContainer
	var asked := self as VBoxContainer
	if ride.get("race") is Dictionary:
		_columns = BoxContainer.new()
		_columns.add_theme_constant_override("separation", 24)
		ridden = UI.vbox(20)
		asked = UI.vbox(20)
		_right = asked
		_columns.add_child(UI.expand(ridden))
		_columns.add_child(asked)
		add_child(RaceCard.card(ride.race, world_of(ride)))
		add_child(_columns)
	ridden.add_child(_figures(ride))
	var chart := _chart(ride)
	if chart:
		_plot = chart.get_child(0)
		ridden.add_child(chart)
	var efforts := _efforts(ride.get("efforts", []))
	if efforts:
		ridden.add_child(efforts)
	if not ride.get("unplanned_efforts", []).is_empty():
		ridden.add_child(_unplanned(ride.unplanned_efforts))
	var look := CoachLookCard.card(ride, func(command: Dictionary) -> void: coach_command.emit(command), false)
	var rating := RideRating.new(ride)
	if rating.is_empty():
		rating.free()
	else:
		_rating = rating
		rating.command_wanted.connect(func(command: Variant) -> void: command_wanted.emit(command))
		asked.add_child(rating)
	# Under the question of how it was, which stays in sight; under everything in
	# a race's pop-up, where the riders and the ride are to be seen at once.
	if look and _columns == null:
		asked.add_child(look)
	var felt := Format.text(ride, "annotation_text")
	if felt:
		asked.add_child(UI.paragraph(felt, "SmallMuted", 1.4))
	var below := _below(ride)
	if below:
		asked.add_child(below)
	if look and _columns != null:
		asked.add_child(look)


func _ready() -> void:
	get_viewport().size_changed.connect(_fit)
	_fit()


func _fit() -> void:
	var window := get_viewport_rect().size
	var two := _columns != null and window.x >= TWO_COLUMNS_FROM
	if _columns != null:
		_columns.vertical = not two
		_right.custom_minimum_size.x = RIGHT_WIDTH if two else 0.0
		set_meta(Popover.WIDTH, TWO_COLUMNS_WIDE if two else 0.0)
	if _plot:
		var others := OTHERS_TWO_COLUMNS if two else OTHERS
		_plot.custom_minimum_size.y = clampf(window.y - others, CHART_LOWEST, CHART_HIGHEST)


func _head(ride: Dictionary) -> Control:
	var swatch := ColorRect.new()
	swatch.color = Tokens.zone(3)
	swatch.custom_minimum_size = Vector2(10, 10)
	swatch.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var title := UI.paragraph(ride.title, "Title", 1.2)
	var named := UI.hbox(10, [swatch, title])
	# One line: a long name gives way to the buttons beside it.
	title.autowrap_mode = TextServer.AUTOWRAP_OFF
	title.clip_text = true
	title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	title.tooltip_text = str(ride.title)
	title.mouse_filter = Control.MOUSE_FILTER_PASS
	var unlink: Variant = ride.get("unlink")
	if unlink is Dictionary:
		# The name takes only what it needs, so that the button stands beside it.
		title.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		title.custom_minimum_size.x = minf(Draw.width(str(ride.title), Tokens.size("title"), "medium") + 2.0, 460.0)
		var button := UnlinkButton.new(str(unlink.label))
		button.pressed.connect(func() -> void:
			command_wanted.emit(unlink.command)
			close_wanted.emit())
		named.add_child(button)
	var about := UI.paragraph(str(ride.facts_text), "Muted")
	var file_name := Format.text(ride, "file_title_text")
	var left := UI.vbox(6, [named, about,
		UI.paragraph(file_name, "SmallMuted") if file_name else null])
	UI.expand(left)
	_more = RideMore.new(ride)
	_more.command_wanted.connect(func(command: Variant) -> void:
		# The pop-up goes first: what is typed in it is given while the ride is there.
		close_wanted.emit()
		command_wanted.emit(command))
	_more.rename_wanted.connect(_rename.bind(ride, named, title))
	_more.closed.connect(func() -> void: _free_up.call_deferred())
	var close := SignButton.cross("Close", func() -> void: close_wanted.emit())
	close.set_meta("focus_key", "close")
	# The button, the dots and the cross are one height, and share a middle line.
	close.custom_minimum_size = Vector2(Tokens.TARGET, Tokens.BAR_BUTTON)
	close.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	_more.custom_minimum_size = Vector2(Tokens.TARGET if _more.text.is_empty() else 0, Tokens.BAR_BUTTON)
	_more.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var again: Variant = ride.get("again")
	var button: Button = null
	if again is Dictionary:
		button = UI.button(str(again.label), "", func() -> void: again_wanted.emit(again.command), Tokens.BAR_BUTTON)
		button.set_meta("focus_key", "ride again")
		button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	# One row, with one middle line.
	var at_end := UI.hbox(14, [button, UI.hbox(2, [_more, close])])
	at_end.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return UI.hbox(16, [left, at_end])


## A field in the name's place, over it, so that nothing moves: Enter or leaving it
## keeps what is typed, Escape leaves the name as it was. An empty name gives the
## ride its own again. A name the core refuses stays in the field, with why.
func _rename(ride: Dictionary, row: Control, title: Label) -> void:
	if not _name:
		_name = TextField.new("", str(ride.title), "ride name")
		_name.name = "Name"
		# The name's place says what it is.
		(_name.get_child(0) as Control).visible = false
		_name.add_theme_constant_override("separation", 0)
		_name.committed.connect(func(said: String) -> void:
			if said != str(ride.title):
				var annotation := {"title": null if said.is_empty() else said}
				name_wanted.emit({"annotate_ride": {"id": ride.id, "annotation": annotation}},
					_named.bind(ride, row, title, _name.edit.text)))
		# What is given is closed by the core's answer.
		_name.edit.text_submitted.connect(func(text: String) -> void:
			if text.strip_edges() == str(ride.title):
				_end_rename(ride, row, title))
		_name.edit.focus_exited.connect(_end_rename.bind(ride, row, title))
		KeptFocus.when_given_up(_name.edit, _end_rename.bind(ride, row, title))
		title.add_child(_name)
		_fit_name(title)
		title.resized.connect(_fit_name.bind(title))
	_show_name(row, title, true)
	_name.edit.grab_focus()
	_name.edit.edit()
	_name.edit.select_all()


## The field takes the name's place: its height, its letters and so its baseline.
func _fit_name(title: Label) -> void:
	var edit := _name.edit
	edit.add_theme_font_override("font", title.get_theme_font("font"))
	edit.add_theme_font_size_override("font_size", title.get_theme_font_size("font_size"))
	for state: String in ["normal", "focus", "read_only"]:
		var box := ThemeBuilder.pad(edit.get_theme_stylebox(state).duplicate(), NAME_PAD, 0)
		edit.add_theme_stylebox_override(state, box)
	edit.custom_minimum_size.y = title.size.y
	# As wide as the row has room, however short the name is.
	var row := title.get_parent() as Control
	_name.position = Vector2(-NAME_PAD, 0)
	_name.size = Vector2(maxf(title.size.x, row.size.x - title.position.x) + NAME_PAD, title.size.y)


## The name and what stands beside it, or the field over them.
func _show_name(row: Control, title: Label, editing: bool) -> void:
	_name.visible = editing
	title.self_modulate.a = 0.0 if editing else 1.0
	for beside in row.get_children():
		if beside is UnlinkButton:
			(beside as Control).modulate.a = 0.0 if editing else 1.0
	if editing:
		_fit_name(title)


func _end_rename(ride: Dictionary, row: Control, title: Label) -> void:
	if not _name.visible:
		return
	_show_name(row, title, false)
	_name.take_back(str(ride.title))
	_free_up.call_deferred()


## The core's answer to a new name; `why` is "" where it was taken.
func _named(why: String, ride: Dictionary, row: Control, title: Label, typed: String) -> void:
	if why.is_empty():
		_end_rename(ride, row, title)
		return
	_show_name(row, title, true)
	_name.refuse(why, typed)
	_name.edit.grab_focus()
	_name.edit.edit()


func _figures(ride: Dictionary) -> Control:
	var figures: Dictionary = ride.figures
	var grid := GridContainer.new()
	grid.columns = 5
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 16)
	# What was not measured is not in the core's list.
	for line: Dictionary in ride.get("figure_list", []):
		if not line.key in SHOWN:
			continue
		var parts := str(line.text).rsplit(" ", true, 1)
		# The unit is set apart, smaller; a time and a share of the FTP have none.
		var has_unit: bool = not line.key in ["duration", "intensity"] and parts.size() == 2
		var figure := Figure.new(parts[0] if has_unit else str(line.text), parts[1] if has_unit else "")
		var box := UI.vbox(2, [UI.paragraph(str(line.name), "TinyMuted", 1.3), figure])
		UI.expand(box)
		grid.add_child(box)
	# A ride without an FTP has no load: the core says why.
	var no_ftp := Format.text(figures, "no_ftp_text")
	return UI.vbox(12, [grid, UI.paragraph(no_ftp, "SmallMuted", 1.4)]) if no_ftp else grid


func _chart(ride: Dictionary) -> Control:
	var series: Variant = ride.get("series")
	if not series or series.get("power_w", []).is_empty():
		return null
	var chart := LineChart.new()
	var total := maxf(float(series.step_s) * series.power_w.size(), 1.0)
	for effort in ride.get("efforts", []):
		if effort.get("start_s") != null:
			chart.bands.append([float(effort.start_s) / total,
				(float(effort.start_s) + float(effort.ridden.s)) / total])
	var hr: Array = series.get("heart_rate_scale") if series.get("heart_rate_scale") else [0, 1]
	chart.series = [
		{"values": series.power_w, "low": 0, "high": series.power_scale_w, "colour": Tokens.c("power"), "area": true},
		{"values": series.heart_rate, "low": hr[0], "high": hr[1], "colour": Tokens.c("heart")},
	]
	var legend := UI.flow(18, [_key(Tokens.c("power"), str(series.power_legend_text))])
	# A key is for a line that is drawn: a ride without a strap has none.
	if series.heart_rate.any(func(beat: Variant) -> bool: return beat != null):
		legend.add_child(_key(Tokens.c("heart"), str(series.heart_rate_legend_text)))
	UI.expand(legend)
	var span := UI.label(Format.text(series, "time_legend_text"), "TinyMuted")
	return UI.vbox(8, [chart, UI.hbox(18, [legend, span])])


func _key(colour: Color, text: String) -> Control:
	var mark := ColorRect.new()
	mark.color = colour
	mark.custom_minimum_size = Vector2(14, 3)
	mark.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.hbox(6, [mark, UI.label(text, "TinyMuted")])


func _efforts(efforts: Array) -> Control:
	if efforts.is_empty():
		return null
	var grid := GridContainer.new()
	grid.columns = 3
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 12)
	for i in efforts.size():
		var effort: Dictionary = efforts[i]
		var head := UI.label(str(effort.head_text), "TinyMuted")
		var values := UI.hbox(6, [UI.label(Format.text(effort, "average_power_text", Format.DASH), "Subtitle")])
		values.get_child(0).add_theme_font_override("font", Fonts.face("regular"))
		if effort.get("target_text") != null:
			var aim := UI.label(str(effort.target_text), "SmallMuted")
			aim.size_flags_vertical = Control.SIZE_SHRINK_END
			values.add_child(aim)
		var rest := UI.label(Format.text(effort, "average_heart_rate_text", " "), "SmallMuted")
		var tile := UI.panel("Effort", UI.vbox(4, [head, values, rest]))
		UI.expand(tile)
		grid.add_child(tile)
	return grid


## What the rider did besides the plan: a sprint in the cool-down.
func _unplanned(efforts: Array) -> Control:
	var grid := GridContainer.new()
	grid.columns = 3
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 12)
	for effort in efforts:
		var head := UI.label(str(effort.head_text), "TinyMuted")
		var values := UI.hbox(6, [UI.label(str(effort.average_power_text), "Subtitle")])
		values.get_child(0).add_theme_font_override("font", Fonts.face("regular"))
		var peak := UI.label(str(effort.max_power_text), "SmallMuted")
		peak.size_flags_vertical = Control.SIZE_SHRINK_END
		values.add_child(peak)
		var tile := UI.panel("Effort", UI.vbox(4, [head, values, UI.label(str(effort.facts_text), "SmallMuted")]))
		UI.expand(tile)
		grid.add_child(tile)
	return UI.vbox(10, [UI.caps("Besides the plan"), grid])


## Where the ride stands with the services, and the way to ask about it; null
## where there is neither.
func _below(ride: Dictionary) -> Control:
	var parts: Array = []
	var services: Array = ride.get("services", [])
	var local: Variant = ride.get("local_row")
	if not services.is_empty() or local is Dictionary and local.get("offer") is Dictionary:
		var rows := ServiceRows.new(services, local)
		# As wide as in the summary; a race's right column gives what it has.
		if _columns == null:
			rows.custom_minimum_size.x = SERVICES_WIDE
			rows.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		rows.command_wanted.connect(func(command: Variant) -> void: command_wanted.emit(command))
		rows.open_wanted.connect(func(url: String) -> void: open_wanted.emit(url))
		parts.append(rows)
	if not CoachLookCard.asks(ride):
		var coach := UI.button("Ask the coach about this ride", "", func() -> void: coach_wanted.emit())
		coach.name = "AskCoach"
		coach.set_meta("focus_key", "ride coach")
		coach.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		parts.append(coach)
	return null if parts.is_empty() else UI.vbox(8, parts)


## A figure with its unit on the same baseline.
class Figure extends Control:
	var value: String
	var unit: String

	func _init(figure: String, figure_unit: String) -> void:
		value = figure
		unit = figure_unit
		custom_minimum_size = Vector2(Draw.width(value, 22, "light") + 4.0 + Draw.width(unit, 13), 29)

	func _draw() -> void:
		var base := Draw.baseline(0, 22, size.y, "light")
		var w := Draw.text(self, Vector2(0, base), value, 22, Tokens.c("text"), "light")
		Draw.text(self, Vector2(w + 6, base), unit, 13, Tokens.c("muted"))
