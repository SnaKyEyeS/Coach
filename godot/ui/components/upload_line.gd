class_name UploadLine
extends VBoxContainer
## Where a ride stands with intervals.icu, in the core's words, and the question
## whether to send it there while the core asks it. `ride` is the content of the
## `review` area's `open`.

signal answered(id: String, send: bool)


static func says_something(ride: Dictionary) -> bool:
	return bool(ride.get("asks_to_upload", false)) or not Format.text(ride, "upload_text").is_empty()


func _init(ride: Dictionary) -> void:
	add_theme_constant_override("separation", 10)
	var id := str(ride.get("id", ""))
	if ride.get("asks_to_upload", false):
		add_child(UI.paragraph("Send this ride to intervals.icu?", "", 1.4))
		var yes := UI.button("Send it", "Primary", func() -> void: answered.emit(id, true))
		var no := UI.button("Not this one", "", func() -> void: answered.emit(id, false))
		yes.set_meta("focus_key", "upload " + id)
		no.set_meta("focus_key", "keep " + id)
		add_child(UI.flow(10, [yes, no]))
	else:
		add_child(UI.paragraph(Format.text(ride, "upload_text"), "SmallMuted", 1.4))
