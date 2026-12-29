class_name StickyFoot
extends Container
## The last thing of a column in a page that scrolls, which stays in sight: in
## its place where the page reaches that far, else at the foot of the window,
## over what goes on beneath.

## Between it and the foot of the window while it is held up.
const CLEAR := 8.0
const GROUP := "sticky foot"

var _plate := PanelContainer.new()
var _is_held := false


func _init(content: Control) -> void:
	add_to_group(GROUP)
	_plate.add_child(content)
	add_child(_plate)
	_plate.minimum_size_changed.connect(update_minimum_size)
	_paint()


## The window's ground behind it, only where something passes beneath.
func _paint() -> void:
	var ground := ThemeBuilder.box(Tokens.c("bg") if _is_held else Color.TRANSPARENT, Color.TRANSPARENT, 0)
	ground.set_expand_margin_all(CLEAR)
	_plate.add_theme_stylebox_override("panel", ground)


## Where it stands now, in the window's layout.
func held_rect() -> Rect2:
	return _plate.get_global_rect()


func _get_minimum_size() -> Vector2:
	return _plate.get_combined_minimum_size()


func _notification(what: int) -> void:
	if what == NOTIFICATION_SORT_CHILDREN:
		fit_child_in_rect(_plate, Rect2(Vector2.ZERO, size))
		_hold()


func _process(_delta: float) -> void:
	_hold()


func _hold() -> void:
	var page := get_parent()
	while page and not page is ScrollContainer:
		page = page.get_parent()
	if not page:
		return
	var room := (page as ScrollContainer).get_global_rect()
	var over := global_position.y + size.y - (room.end.y - CLEAR)
	_plate.position.y = -ceilf(maxf(over, 0.0))
	if (over > 0.0) != _is_held:
		_is_held = over > 0.0
		_paint()
