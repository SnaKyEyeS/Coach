extends CenterContainer
## The end of a ride until the screen after it is approved: that it is saved,
## and whatever went wrong.

signal done
signal upload_answered(id: String, send: bool)


## `ride` is the saved ride as the `review` area has it, or {} while it is not there.
func _init(end: Dictionary, set_up: Dictionary, live: Dictionary, ride := {}) -> void:
	var saved: bool = end.get("ride") != null or end.get("directory") != null
	var list := UI.vbox(14)
	# Why there is no ride, if the rider did not discard it: the core's sentence.
	var nothing := Format.text(end, "nothing_kept")
	var title := UI.label("Ride saved" if saved else "Ride not kept" if nothing else "Ride discarded", "H1")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	list.add_child(title)
	if nothing:
		var why := UI.paragraph(nothing, "Muted")
		why.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(why)
	if saved and not live.is_empty():
		var facts := UI.label("%s · %s" % [Format.text(set_up, "title", "Ride"), Format.span(live.get("elapsed"))], "Muted")
		facts.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(facts)
	if end.get("trainer") is String and end.trainer == "not_released":
		var warning := UI.paragraph("The trainer may still hold a load. Unplug it before touching the pedals.", "")
		warning.add_theme_color_override("font_color", Tokens.c("bad_text"))
		warning.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(warning)
	for problem in end.get("problems", []):
		var line := UI.paragraph(str(problem), "")
		line.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(line)
	if not ride.is_empty():
		var kept := UI.label(Format.text(ride, "saved_text"), "SmallMuted")
		kept.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(kept)
		if UploadLine.says_something(ride):
			var upload := UploadLine.new(ride)
			upload.answered.connect(func(id: String, send: bool) -> void: upload_answered.emit(id, send))
			list.add_child(upload)
	var button := UI.button("Back to the calendar", "Primary", func() -> void: done.emit(), 46)
	list.add_child(button)
	button.ready.connect(func() -> void: button.grab_focus(true))
	list.custom_minimum_size.x = 420
	add_child(UI.panel("Modal", list))
