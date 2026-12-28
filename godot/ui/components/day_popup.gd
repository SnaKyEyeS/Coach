extends RefCounted
## The pop-up of a day that holds several things: each of them with what can be
## done with it, and no pop-up over the pop-up.

const PlannedPopover := preload("res://ui/components/planned_popover.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")


## `heading` names the day; `cards` are the calendar's cards of it.
static func open(shell: Shell, core: CoreProxy, heading: String, cards: Array) -> void:
	var close := UI.icon_button("×", "Close", func() -> void: shell.close_popover(), 22)
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	var title := UI.paragraph(heading, "Title", 1.2)
	var box := UI.vbox(14, [UI.hbox(16, [UI.expand(title), close])])
	box.name = "DayPopup"
	for card: Dictionary in cards:
		box.add_child(UI.rule())
		if card.get("ride") == null:
			var body := PlannedPopover.new(card, true)
			PlannedPopup.wire(shell, body)
			box.add_child(body)
		else:
			box.add_child(_ridden(shell, core, card))
	shell.open_popover(Popover.new(box, 560.0))


static func _ridden(shell: Shell, core: CoreProxy, card: Dictionary) -> Control:
	var id := str(card.ride)
	var box := UI.vbox(8, [UI.vbox(2, [UI.paragraph(str(card.title), "Subtitle", 1.2),
		UI.paragraph(str(card.facts_text), "Muted")])])
	if not (card.blocks as Array).is_empty():
		box.add_child(ProfileView.new(card.blocks, 40, 3.0, 3.0, "Ride profile"))
	var button := UI.button("Open", "", func() -> void: RidePopup.open(shell, core, id))
	button.custom_minimum_size.x = 140
	button.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	button.set_meta("focus_key", "open " + id)
	box.add_child(button)
	return box
