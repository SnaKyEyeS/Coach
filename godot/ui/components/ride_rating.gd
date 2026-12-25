class_name RideRating
extends PanelContainer
## What the rider says of a ride: how it felt, the effort, a note. Draws what the
## core offers of `ride_review.ride` and sends its commands as they are; the note
## is the one command made here, as the core asks. A row the state does not have
## is left out; `is_empty` if it has none of the three.

signal command_wanted(command: Variant)

var _note: TextField


func _init(ride: Dictionary) -> void:
	theme_type_variation = "Card"
	var rows: Array = [UI.caps("How was it?")]
	var feel: Array = ride.get("feel_offers", [])
	if not feel.is_empty():
		rows.append(_feel(feel))
	var effort: Array = ride.get("effort_offers", [])
	if not effort.is_empty():
		rows.append(UI.label(Format.text(ride, "effort_scale_text"), "TinyMuted"))
		rows.append(_effort(effort))
	var note: Variant = ride.get("note_offer")
	if note is Dictionary:
		rows.append(_note_field(str(ride.id), str(note.label), Format.text(ride, "note_text")))
	add_child(UI.vbox(8, rows))


func is_empty() -> bool:
	return get_child(0).get_child_count() < 2


## Sends what is typed and not yet sent, before the page goes.
func give() -> void:
	if _note:
		_note.commit()


func _feel(offers: Array) -> Control:
	var options: Array = []
	var chosen := ""
	for i in offers.size():
		options.append([str(i), str(offers[i].label)])
		if offers[i].is_chosen:
			chosen = str(i)
	var row := Segmented.new(options, chosen)
	row.name = "Feel"
	row.chosen.connect(func(value: String) -> void: _send(offers[int(value)]))
	for button: Button in row.find_children("*", "Button", true, false):
		button.set_meta("focus_key", "feel " + button.text)
		button.custom_minimum_size.y = 32
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return row


func _effort(offers: Array) -> Control:
	var row := UI.hbox(2)
	row.name = "Effort"
	for offer: Dictionary in offers:
		var one := UI.button(str(offer.label), "SegmentOn" if offer.is_chosen else "Segment",
			_send.bind(offer), 28)
		one.set_meta("focus_key", "effort " + str(offer.label))
		one.disabled = offer.refused_text != null
		row.add_child(UI.expand(one))
	return row


func _note_field(id: String, asks: String, text: String) -> Control:
	_note = TextField.new("", text, "ride note")
	_note.name = "Note"
	KeptFocus.as_note(_note.edit)
	# The words that ask for it stand in the field.
	(_note.get_child(0) as Control).visible = false
	_note.edit.placeholder_text = asks
	_note.edit.custom_minimum_size.y = 32
	_note.committed.connect(func(said: String) -> void:
		command_wanted.emit({"annotate_ride": {"id": id, "annotation": {"note": said}}}))
	return _note


## The one that already holds has nothing to send.
func _send(offer: Dictionary) -> void:
	if not offer.is_chosen and offer.refused_text == null:
		command_wanted.emit(offer.command)
