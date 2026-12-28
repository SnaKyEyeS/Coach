class_name PageColumn
extends Container
## The column a page stands in: its content, centred, no wider than the named
## width of `Tokens.PAGE` with the page's margin at each side. Below that it
## fills. A screen does not make one: it names its width (`Screen.page_width`).

var width_name := ""
## The most the content is made high where it needs no more; 0 for no limit.
var tall := 0.0


func _init(content: Control, named: String) -> void:
	assert(Tokens.PAGE.has(named), "no page width " + named)
	name = "PageColumn"
	width_name = named
	size_flags_horizontal = content.size_flags_horizontal | Control.SIZE_EXPAND_FILL
	size_flags_vertical = content.size_flags_vertical
	add_child(content)
	content.visibility_changed.connect(update_minimum_size)


## Another name of `Tokens.PAGE`, for one that stays while pages change.
func set_width(named: String) -> void:
	assert(Tokens.PAGE.has(named), "no page width " + named)
	if named != width_name:
		width_name = named
		queue_sort()


func _get_minimum_size() -> Vector2:
	var content := get_child(0) as Control
	return content.get_combined_minimum_size() if content.visible else Vector2.ZERO


func _notification(what: int) -> void:
	if what != NOTIFICATION_SORT_CHILDREN:
		return
	var content := get_child(0) as Control
	# Content that cannot be so narrow keeps what it needs.
	var wide := minf(size.x, maxf(Tokens.page_column(width_name), content.get_combined_minimum_size().x))
	var high := size.y if tall <= 0.0 else minf(size.y, maxf(tall, content.get_combined_minimum_size().y))
	fit_child_in_rect(content, Rect2(floorf((size.x - wide) / 2.0), 0.0, wide, high))
