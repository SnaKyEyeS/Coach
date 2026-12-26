class_name UploadLine
extends VBoxContainer
## Where a ride stands with intervals.icu, in the core's words, and the question
## whether to send it there while the core asks it, and below that where what the
## rider says of it stands, in the core's words. `ride` is the content of the
## `review` area's `open`.

signal answered(id: String, send: bool)


static func says_something(ride: Dictionary) -> bool:
	return bool(ride.get("asks_to_upload", false)) or not Format.text(ride, "upload_text").is_empty() \
		or not Format.text(ride, "annotation_text").is_empty()


func _init(ride: Dictionary) -> void:
	add_theme_constant_override("separation", 10)
	var id := str(ride.get("id", ""))
	if ride.get("asks_to_upload", false):
		add_child(UI.paragraph("Send this ride to intervals.icu?", "", 1.4))
		var answers := UI.flow(10)
		for offer: Dictionary in ride.offers:
			var send: bool = offer.action == CoreTypes.Action.UPLOAD
			if send or offer.action == CoreTypes.Action.KEEP_HERE:
				var button := UI.button(str(offer.label), "Primary" if send else "",
					func() -> void: answered.emit(id, send))
				button.set_meta("focus_key", ("upload " if send else "keep ") + id)
				answers.add_child(button)
		add_child(answers)
	elif not Format.text(ride, "upload_text").is_empty():
		add_child(UI.paragraph(Format.text(ride, "upload_text"), "SmallMuted", 1.4))
	if not Format.text(ride, "annotation_text").is_empty():
		add_child(UI.paragraph(Format.text(ride, "annotation_text"), "SmallMuted", 1.4))
