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
## short look, so that what stands under it does not move. Where the core says
## that a look wants the coach's settings, the card leads there.
static func card(ride: Dictionary, wanted: Callable, keeps_room := true) -> Control:
	var look: Variant = ride.get("coach_look")
	if not look is Dictionary:
		return null
	var box := UI.vbox(8, [UI.caps("Your coach")])
	match str(look.state):
		"writing":
			var line := UI.hbox(10, [WorkingDots.new(),
				UI.label("Looking at your ride", "SmallMuted")])
			box.add_child(_room(line, keeps_room))
		"ready":
			var words := RichTextLabel.new()
			words.bbcode_enabled = true
			words.fit_content = true
			words.scroll_active = false
			words.selection_enabled = true
			words.focus_mode = Control.FOCUS_CLICK
			words.text = Markdown.to_bbcode(Format.text(look, "text").strip_edges())
			box.add_child(_room(words, keeps_room))
		_:
			box.add_child(UI.paragraph(Format.text(look, "problem_text"), "Muted", 1.45))
	for one: Array in [["ask", "Ask about this ride", "Link"], ["retry", "Try again", "Pill"]]:
		var command: Variant = look.get(one[0])
		# While he writes there is nothing to ask about yet.
		if command is Dictionary and str(look.state) != "writing":
			var button: Button = UI.button(one[1], one[2], func() -> void: wanted.call(command), BUTTON)
			button.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			button.set_meta("focus_key", "look " + one[0])
			# A link's words stand in line with the text above it.
			var held: Control = UI.margin(button, -6, 0, 0, 0) if one[2] == "Link" else button
			held.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
			box.add_child(held)
	if look.get("wants_settings", false):
		var settings := UI.button("Coach settings", "Link",
			func() -> void: wanted.call({"coach_settings": {}}), BUTTON)
		settings.set_meta("focus_key", "coach settings")
		var held := UI.margin(settings, -6, 0, 0, 0)
		held.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		box.add_child(held)
	# The room of the button to come, while there is none.
	if keeps_room and str(look.state) == "writing":
		var later := Control.new()
		later.custom_minimum_size.y = BUTTON
		box.add_child(later)
	var panel := UI.panel("Card", box)
	panel.name = "CoachLook"
	return panel


## What holds his words, or says that he is on them.
static func _room(content: Control, keeps: bool) -> Control:
	var room: Container = LookRoom.new() if keeps else UI.vbox(0)
	room.add_child(content)
	return room


const BUTTON := 28


## As high as a look of usual length at the width it has, and as what it holds
## where that is more: what stands under the card then does not move as the
## words arrive.
class LookRoom extends Container:
	## A look of about 300 characters, which is measured and never shown.
	const USUAL := "A steady ride, well paced from the first kilometre to the last, with the " \
		+ "heart rate where one would expect it for the work done. The efforts were even, " \
		+ "the climbs a little harder than planned. Nothing to change in the days to come: " \
		+ "keep the next session as it is and ride the weekend easy, please."

	## Lays the usual look out, as the words are.
	var _usual := RichTextLabel.new()

	func _init() -> void:
		_usual.text = USUAL
		_usual.scroll_active = false
		_usual.visible = false
		add_child(_usual, false, Node.INTERNAL_MODE_BACK)
		resized.connect(update_minimum_size)

	func _get_minimum_size() -> Vector2:
		var high := 0.0
		for child: Control in get_children():
			high = maxf(high, child.get_combined_minimum_size().y)
		if size.x > 0.0 and is_inside_tree():
			_usual.size = Vector2(size.x, 0.0)
			high = maxf(high, _usual.get_content_height())
		return Vector2(0, high)

	func _notification(what: int) -> void:
		if what == NOTIFICATION_SORT_CHILDREN:
			for child: Control in get_children():
				fit_child_in_rect(child, Rect2(Vector2.ZERO, Vector2(size.x, child.get_combined_minimum_size().y)))
		elif what == NOTIFICATION_THEME_CHANGED:
			update_minimum_size()
