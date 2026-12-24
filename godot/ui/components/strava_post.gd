class_name StravaPostView
extends VBoxContainer
## A ride made ready for Strava, as the pop-up the shell puts over whatever is
## on screen: the words to paste, the file, where to upload it and what the
## rider says of it afterwards. `post` is the content of the `strava_post` area;
## every word of the post is the core's.

signal close_wanted
## An offer's command, to be sent as it is.
signal command_wanted(command: Variant)
## Words for the clipboard.
signal copy_wanted(text: String)
## A folder or a page to open outside the app.
signal open_wanted(what: String)

const WIDTH := 700.0


## `when` is when the ride was, in the core's words, or empty.
func _init(post: Dictionary, when := "") -> void:
	add_theme_constant_override("separation", 14)
	add_child(_head(when))
	add_child(_field("Title", str(post.title), "title"))
	add_child(_field("Description", str(post.description), "description"))
	add_child(_file(str(post.file_name), str(post.folder_path)))
	var drawn := _drawn(post.get("preview"))
	if drawn:
		add_child(drawn)
	var notes := UI.vbox(2)
	for note in post.get("notes", []):
		notes.add_child(UI.paragraph(str(note), "SmallMuted", 1.35))
	add_child(notes)
	add_child(UI.rule())
	add_child(_foot(str(post.upload_url), post.get("offers", [])))


func _head(when: String) -> Control:
	var words := UI.vbox(2, [UI.label("Ready for Strava", "Title")])
	if when:
		words.add_child(UI.label(when, "Muted"))
	var close := UI.icon_button("×", "Close", func() -> void: close_wanted.emit(), 22)
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	close.set_meta("focus_key", "post close")
	return UI.hbox(12, [UI.expand(words), close])


## Words to paste: read them, and take them with "Copy".
func _field(name_of: String, text: String, key: String) -> Control:
	var well := UI.panel("Well", UI.paragraph(text, "", 1.4))
	UI.expand(well)
	var button := UI.button("Copy", "", Callable(), 32)
	button.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	button.custom_minimum_size.x = 78
	button.name = "Copy" + name_of
	button.set_meta("focus_key", "post copy " + key)
	button.pressed.connect(func() -> void:
		copy_wanted.emit(text)
		button.text = "Copied"
		# A tween of the button's own ends with it.
		var later := button.create_tween()
		later.tween_interval(1.5)
		later.tween_callback(button.set_text.bind("Copy")))
	return UI.vbox(6, [UI.caps(name_of), UI.hbox(10, [well, button])])


func _file(file_name: String, folder: String) -> Control:
	var words := UI.vbox(2, [UI.paragraph(file_name, "", 1.3), UI.paragraph(folder, "SmallMuted", 1.3)])
	var button := UI.button("Open folder", "", func() -> void: open_wanted.emit(folder), 32)
	button.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	button.set_meta("focus_key", "post folder")
	return UI.vbox(6, [UI.caps("File"), UI.hbox(10, [UI.expand(words), button])])


## The road of the file, from above and from the side; null without either.
func _drawn(of: Variant) -> Control:
	if of == null:
		return null
	var preview := CoreTypes.RoutePreview.new(of)
	var map := preview.map
	var altitudes: Array = preview.slices.map(func(slice: CoreTypes.Slice) -> float:
		return lerpf(preview.lowest_m, preview.highest_m, slice.from))
	var row := UI.hbox(12)
	if map.size() > 1:
		var from_above := RouteMap.new(map)
		from_above.name = "Map"
		from_above.custom_minimum_size = Vector2(200, 130)
		row.add_child(from_above)
	if altitudes.size() > 1:
		var from_the_side := Heights.new(altitudes)
		from_the_side.name = "Heights"
		row.add_child(UI.expand(from_the_side))
	if row.get_child_count() == 0:
		row.free()
		return null
	return UI.vbox(6, [UI.caps("What Strava gets"), row])


func _foot(upload_url: String, offers: Array) -> Control:
	var upload := UI.button("Open Strava's upload page", "Primary",
		func() -> void: open_wanted.emit(upload_url), 36)
	upload.set_meta("focus_key", "post upload")
	upload.ready.connect(func() -> void: upload.grab_focus(true))
	var options: Array = []
	var chosen := ""
	for offer: Dictionary in offers:
		options.append([str(offer.action), str(offer.label)])
		if offer.is_chosen:
			chosen = str(offer.action)
	var said := Segmented.new(options, chosen)
	for button: Button in said.find_children("*", "Button", true, false):
		button.custom_minimum_size.y = 34
		button.set_meta("focus_key", "post " + str(button.get_meta("value")))
	said.chosen.connect(func(value: String) -> void:
		for offer: Dictionary in offers:
			if str(offer.action) == value and offer.command != null:
				command_wanted.emit(offer.command))
	var afterwards := UI.label("Afterwards", "SmallMuted")
	var after := UI.hbox(8, [afterwards, said])
	for node: Control in [after, upload, afterwards]:
		node.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.flow(12, [upload, UI.spacer(), after])


## The altitudes as they are in the file, at even distances: their shape.
class Heights extends Control:
	## A road flatter than this many metres is drawn flat, not stretched to fill.
	const LEAST_SPAN := 40.0

	var altitudes: Array

	func _init(of: Array) -> void:
		altitudes = of
		custom_minimum_size = Vector2(120, 130)
		mouse_filter = Control.MOUSE_FILTER_IGNORE
		resized.connect(queue_redraw)

	func _draw() -> void:
		var lowest: float = altitudes.min()
		var span := maxf(float(altitudes.max()) - lowest, LEAST_SPAN)
		var base := size.y - 4.0
		var top := PackedVector2Array()
		for i in altitudes.size():
			top.append(Vector2(size.x * i / (altitudes.size() - 1),
				base - 3.0 - (float(altitudes[i]) - lowest) / span * (base - 9.0)))
		var area := top.duplicate()
		area.append(Vector2(size.x, base))
		area.append(Vector2(0, base))
		draw_colored_polygon(area, Color(Tokens.c("text"), 0.12))
		draw_polyline(top, Tokens.c("text_soft"), 1.5, true)
