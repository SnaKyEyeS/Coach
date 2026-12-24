extends VBoxContainer
## The basic data of a past session: ten figures, power and heart rate, the
## efforts. Reads the `review` area.

signal close_wanted
signal publish_wanted(id: String)
signal coach_wanted(title: String)
signal upload_answered(id: String, send: bool)

const Self := preload("res://ui/screens/home/session_popover.gd")


static func popover(review: Dictionary, id: String) -> Popover:
	var layer := Popover.new(content(review, id))
	layer.set_meta("ride", id)
	return layer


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
	add_child(_figures(ride.figures))
	var chart := _chart(ride)
	if chart:
		add_child(chart)
	var efforts := _efforts(ride.get("efforts", []))
	if efforts:
		add_child(efforts)
	if not ride.get("unplanned_efforts", []).is_empty():
		add_child(_unplanned(ride.unplanned_efforts))
	if UploadLine.says_something(ride):
		var upload := UploadLine.new(ride)
		upload.answered.connect(func(id: String, send: bool) -> void: upload_answered.emit(id, send))
		add_child(upload)
	add_child(_actions(ride))


func _head(ride: Dictionary) -> Control:
	var swatch := ColorRect.new()
	swatch.color = Tokens.zone(3)
	swatch.custom_minimum_size = Vector2(10, 10)
	swatch.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var title := UI.paragraph(ride.title, "Title", 1.2)
	var facts := PackedStringArray([str(ride.when)])
	if not ride.get("is_imported", false):
		facts.append("indoor")
	if ride.get("planned"):
		facts.append(Format.text(ride.planned, "verdict_text", "planned session"))
	var left := UI.vbox(6, [UI.hbox(10, [swatch, title]), UI.paragraph(" · ".join(facts), "Muted")])
	UI.expand(left)
	var hint := PanelContainer.new()
	hint.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line_strong"), 4), 8, 2))
	hint.add_child(UI.label("Esc", "TinyMuted"))
	hint.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var close := UI.icon_button("×", "Close", func() -> void: close_wanted.emit(), 22)
	var right := UI.hbox(10, [hint, close])
	right.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	return UI.hbox(16, [left, right])


func _figures(figures: Dictionary) -> Control:
	var grid := GridContainer.new()
	grid.columns = 5
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 16)
	var intensity: Variant = figures.get("intensity")
	var cells := [
		["Duration", Format.span(figures.get("duration")), ""],
		["Distance", Format.one_decimal(_km(figures.get("distance_m"))), "km"],
		["Average power", Format.whole(figures.get("average_power_w")), "W"],
		["Normalised power", Format.whole(figures.get("normalized_power_w")), "W"],
		["Load", Format.whole(figures.get("load")), ""],
		["Average heart rate", Format.whole(figures.get("average_heart_rate")), "bpm"],
		["Max heart rate", Format.whole(figures.get("max_heart_rate")), "bpm"],
		["Cadence", Format.whole(figures.get("cadence_rpm")), "rpm"],
		["Intensity", Format.whole(null if intensity == null else float(intensity) * 100.0), "% of FTP"],
		["Work", Format.whole(figures.get("work_kj")), "kJ"],
	]
	for cell in cells:
		var figure := Figure.new(cell[1], cell[2])
		var box := UI.vbox(2, [UI.paragraph(cell[0], "TinyMuted", 1.3), figure])
		UI.expand(box)
		grid.add_child(box)
	return grid


## A unit of length, not a derived figure.
func _km(metres: Variant) -> Variant:
	return null if metres == null else float(metres) / 1000.0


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
	var legend := UI.flow(18, [
		_key(Tokens.c("power"), "Power, 0–%s W" % Format.whole(series.power_scale_w)),
		_key(Tokens.c("heart"), "Heart rate, %s–%s bpm" % [Format.whole(hr[0]), Format.whole(hr[1])]),
	])
	UI.expand(legend)
	var span := UI.label("0:00 – " + Format.span(ride.figures.get("elapsed")), "TinyMuted")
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
		var ridden: bool = effort.get("average_power_w") != null
		var head := UI.label("%s · %s" % [effort.name,
			effort.ridden.text if ridden else "not ridden"], "TinyMuted")
		var values := UI.hbox(6, [UI.label(Format.whole(effort.get("average_power_w"), "W"), "Subtitle")])
		values.get_child(0).add_theme_font_override("font", Fonts.face("regular"))
		var target: Variant = effort.get("target_w")
		if target:
			var range_text := Format.whole(target[0])
			if Format.whole(target[1]) != range_text:
				range_text += "–" + Format.whole(target[1])
			var aim := UI.label("target %s W" % range_text, "SmallMuted")
			aim.size_flags_vertical = Control.SIZE_SHRINK_END
			values.add_child(aim)
		var rest := UI.label(Format.whole(effort.get("average_heart_rate"), "bpm") + " average"
			if effort.get("average_heart_rate") != null else " ", "SmallMuted")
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
		var head := UI.label("%s · %s" % [effort.name, Format.span(effort.ridden)], "TinyMuted")
		var values := UI.hbox(6, [UI.label(Format.whole(effort.average_power_w, "W"), "Subtitle")])
		values.get_child(0).add_theme_font_override("font", Fonts.face("regular"))
		var peak := UI.label("max %s W" % Format.whole(effort.max_power_w), "SmallMuted")
		peak.size_flags_vertical = Control.SIZE_SHRINK_END
		values.add_child(peak)
		var rest := "asked: %s W" % Format.whole(effort.target_w)
		if effort.get("max_heart_rate") != null:
			rest += " · %s bpm" % Format.whole(effort.max_heart_rate)
		var tile := UI.panel("Effort", UI.vbox(4, [head, values, UI.label(rest, "SmallMuted")]))
		UI.expand(tile)
		grid.add_child(tile)
	return UI.vbox(10, [UI.caps("Besides the plan"), grid])


func _actions(ride: Dictionary) -> Control:
	var open := UI.button("Open in intervals.icu", "")
	var page := Format.text(ride, "upload_page")
	open.disabled = page.is_empty()
	if page:
		open.pressed.connect(func() -> void: OS.shell_open(page))
	else:
		open.tooltip_text = "This ride is not on intervals.icu."
	var publish := UI.button("Publish to Strava", "", func() -> void: publish_wanted.emit(str(ride.id)))
	_say_publication(publish, ride.get("publication"))
	var coach := UI.button("Ask the coach about this ride", "",
		func() -> void: coach_wanted.emit(str(ride.title)))
	var row := UI.flow(10, [open, publish, coach])
	var publication: Variant = ride.get("publication")
	if publication is Dictionary and publication.has("not_available"):
		# Said where it is read: a tooltip is found by few.
		return UI.vbox(8, [row, UI.paragraph(str(publication.not_available), "SmallMuted", 1.4)])
	return row


## The core's word for how far a publication is: "open", "declined",
## {"wanted": where the ride stands}, or {"not_available": why}.
func _say_publication(button: Button, publication: Variant) -> void:
	if publication is Dictionary and publication.has("not_available"):
		button.disabled = true
		return
	if not publication is Dictionary or not publication.has("wanted"):
		return
	button.disabled = true
	var transfer: Variant = publication.wanted
	button.text = "Will be published to Strava"
	if transfer is Dictionary and transfer.has("sent"):
		button.text = "Published to Strava"
	elif transfer is Dictionary and transfer.has("refused"):
		button.text = "Strava refused it"
		button.tooltip_text = str(transfer.refused)
	elif transfer is Dictionary and transfer.has("waiting"):
		button.tooltip_text = Format.text(transfer.waiting, "problem")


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
