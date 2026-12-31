extends RefCounted
## The pop-up of a day that holds several things: each of them with what can be
## done with it, and no pop-up over the pop-up.

const PlannedPopover := preload("res://ui/components/planned_popover.gd")
const PlannedPopup := preload("res://ui/components/planned_popup.gd")
const RidePopup := preload("res://ui/components/ride_popup.gd")


## `heading` names the day; `cards` are the calendar's cards of it, and `entries`
## what the core says of each here, in the same order.
static func open(shell: Shell, core: CoreProxy, heading: String, cards: Array,
		entries: Array) -> void:
	var close := UI.icon_button("×", "Close", func() -> void: shell.close_popover(), 22)
	close.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	var title := UI.paragraph(heading, "Title", 1.2)
	var box := UI.vbox(14, [UI.hbox(16, [UI.expand(title), close])])
	box.name = "DayPopup"
	for i in cards.size():
		# The day stands over the pop-up: the card's own line of it says it again.
		var card: Dictionary = (cards[i] as Dictionary).duplicate()
		card.facts_text = entries[i].facts_text
		card.plan_name = entries[i].plan_name
		box.add_child(UI.rule())
		if card.get("ride") == null:
			var body := PlannedPopover.new(card, true, shell.difference_of(str(card.session)))
			PlannedPopup.wire(shell, body)
			box.add_child(body)
		else:
			box.add_child(_ridden(shell, core, card, entries[i].again))
	shell.open_popover(Popover.new(box, 560.0))


static func _ridden(shell: Shell, core: CoreProxy, card: Dictionary, again: Variant) -> Control:
	var id := str(card.ride)
	var box := UI.vbox(8, [UI.vbox(2, [UI.paragraph(str(card.title), "Subtitle", 1.2),
		UI.paragraph(str(card.facts_text), "Muted")])])
	var plan := Format.text(card, "plan_name")
	if plan:
		box.get_child(0).add_child(UI.label(plan, "TinyMuted"))
	if not (card.blocks as Array).is_empty():
		box.add_child(ProfileView.new(card.blocks, 40, 3.0, 3.0, "Ride profile"))
	var button := UI.button("Open", "", func() -> void: RidePopup.open(shell, core, id))
	button.custom_minimum_size.x = 140
	button.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	button.set_meta("focus_key", "open " + id)
	var row := UI.hbox(8, [button])
	if again is Dictionary:
		var ride := UI.button(str(again.label), "", func() -> void:
			shell.close_popover()
			shell.prepare(again.command))
		ride.custom_minimum_size.x = 140
		ride.set_meta("focus_key", "again " + id)
		row.add_child(ride)
	box.add_child(row)
	return box
