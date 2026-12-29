class_name CoachLookCard
extends RefCounted
## "Your coach" beside a saved ride: what he said of it by himself, that he is
## looking, or that he could not. It draws the ride's `coach_look`.


## Whether the card offers to ask him about the ride, or will: there is one way to
## that on a page.
static func asks(ride: Dictionary) -> bool:
	var look: Variant = ride.get("coach_look")
	return look is Dictionary and (str(look.state) == "writing"
		or (str(look.state) == "ready" and look.get("ask") != null))


## The card, or null where there is no look. A press is given to `wanted`, a
## command of the chat's. With `keeps_room` it is as tall while he writes as with a
## short look, so that what stands under it does not move.
static func card(ride: Dictionary, wanted: Callable, keeps_room := true) -> Control:
	var look: Variant = ride.get("coach_look")
	if not look is Dictionary:
		return null
	var box := UI.vbox(8, [UI.caps("Your coach")])
	match str(look.state):
		"writing":
			var line := UI.hbox(10, [WorkingDots.new(),
				UI.label("Looking at your ride", "SmallMuted")])
			box.add_child(line)
			# The room of a few lines, so that the page under it rarely moves as
			# the words come.
			box.custom_minimum_size.y = RESERVED if keeps_room else 0.0
		"ready":
			var words := RichTextLabel.new()
			words.bbcode_enabled = true
			words.fit_content = true
			words.scroll_active = false
			words.selection_enabled = true
			words.focus_mode = Control.FOCUS_CLICK
			words.text = Markdown.to_bbcode(Format.text(look, "text").strip_edges())
			box.add_child(words)
			box.custom_minimum_size.y = RESERVED if keeps_room else 0.0
		_:
			box.add_child(UI.paragraph(Format.text(look, "problem_text"), "Muted", 1.45))
	for one: Array in [["ask", "Ask about this ride", "Link"], ["retry", "Try again", "Pill"]]:
		var command: Variant = look.get(one[0])
		# While he writes there is nothing to ask about yet.
		if command is Dictionary and str(look.state) != "writing":
			var button: Button = UI.button(one[1], one[2], func() -> void: wanted.call(command), 28)
			button.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			button.set_meta("focus_key", "look " + one[0])
			# A link's words stand in line with the text above it.
			var held: Control = UI.margin(button, -6, 0, 0, 0) if one[2] == "Link" else button
			held.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			box.add_child(held)
	var panel := UI.panel("Card", box)
	panel.name = "CoachLook"
	return panel


## What a short look takes with its button.
const RESERVED := 100.0
