extends CenterContainer
## The end of a ride until the screen after it is approved: that it is saved,
## and whatever went wrong.

signal done
## To make the FIT file of the ride again.
signal fit_wanted(id: String)


func _init(end: Dictionary, set_up: Dictionary, live: Dictionary, has_fit := false) -> void:
	var saved: bool = end.get("ride") != null or end.get("directory") != null
	var list := UI.vbox(14)
	var title := UI.label(Format.text(end, "title"), "H1")
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	list.add_child(title)
	# Why there is no ride, if the rider did not discard it: the core's sentence.
	var nothing := Format.text(end, "nothing_kept")
	if nothing:
		var why := UI.paragraph(nothing, "Muted")
		why.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(why)
	if saved and not live.is_empty():
		var facts := UI.label("%s · %s" % [Format.text(set_up, "title", "Ride"), Format.span(live.get("elapsed"))], "Muted")
		facts.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(facts)
	var held := Format.text(end, "trainer_warning")
	if held:
		var warning := UI.paragraph(held, "")
		warning.add_theme_color_override("font_color", Tokens.c("bad_text"))
		warning.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(warning)
	for problem in end.get("problems", []):
		var line := UI.paragraph(str(problem), "")
		line.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(line)
	if has_fit:
		var made := UI.label("The FIT file has been made.", "")
		made.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		list.add_child(made)
	else:
		for offer: Dictionary in end.get("offers", []):
			if offer.action == CoreTypes.Action.MAKE_FILE:
				var id := str(end.ride)
				list.add_child(UI.button(str(offer.label), "", func() -> void: fit_wanted.emit(id)))
	var button := UI.button("Back home", "Primary", func() -> void: done.emit(), Tokens.TARGET_LARGE)
	list.add_child(button)
	button.ready.connect(func() -> void: button.grab_focus(true))
	list.custom_minimum_size.x = 420
	add_child(UI.panel("Modal", list))
