extends MarginContainer
## The block around today: as high as its content asks, and more only so far as
## its workout pictures may still grow (`Tokens.PROFILE_MAX`). What a tall window
## has beyond that goes to the rest of the page.

var _pictures: Array[Node]


func _init(content: Control) -> void:
	add_child(content)
	_pictures = content.find_children("*", "Control", true, false).filter(
		func(node: Node) -> bool: return node is ProfileView)
	size_flags_vertical = Control.SIZE_EXPAND_FILL
	for picture: Control in _pictures:
		picture.custom_maximum_size = Vector2(-1, Tokens.PROFILE_MAX)
	minimum_size_changed.connect(update_maximum_size)


func _get_maximum_size() -> Vector2:
	var high := get_combined_minimum_size().y
	for picture: Control in _pictures:
		high += maxf(Tokens.PROFILE_MAX - picture.get_combined_minimum_size().y, 0.0)
	return Vector2(-1, high)
