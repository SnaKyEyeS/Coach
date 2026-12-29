class_name ShownRings
extends Node
## In a scrolling page: whatever takes the keyboard at its edge is brought into
## view with its ring, not just with its box. The engine's own following stops
## at the box.

## What `ThemeBuilder.focus_ring` reaches beyond a control.
const RING := 3.0


## Has `page` follow the keyboard so.
static func on(page: ScrollContainer) -> void:
	page.follow_focus = true
	# Internal: the page's content stays its first child.
	page.add_child(ShownRings.new(), false, Node.INTERNAL_MODE_BACK)


func _enter_tree() -> void:
	get_viewport().gui_focus_changed.connect(_on_focus)


func _exit_tree() -> void:
	get_viewport().gui_focus_changed.disconnect(_on_focus)


func _on_focus(control: Control) -> void:
	# After the engine has scrolled, and the page has its places.
	if get_parent().is_ancestor_of(control):
		_show.call_deferred(control)


func _show(control: Variant) -> void:
	var page := get_parent() as ScrollContainer
	# A ring the pointer left unseen needs no room.
	if not is_instance_valid(control) or not is_inside_tree() or not (control as Control).is_visible_in_tree() \
			or not (control as Control).has_focus(true):
		return
	var rect := (control as Control).get_global_rect().grow(RING)
	var room := page.get_global_rect()
	# What is held at the foot covers the page under it.
	for foot: StickyFoot in get_tree().get_nodes_in_group(StickyFoot.GROUP):
		if not page.is_ancestor_of(foot):
			continue
		var held := foot.held_rect()
		if foot.is_ancestor_of(control):
			return
		if rect.position.x < held.end.x and rect.end.x > held.position.x:
			room.size.y = minf(room.size.y, held.position.y - room.position.y)
	if rect.end.y > room.end.y:
		page.scroll_vertical += ceili(minf(rect.end.y - room.end.y, rect.position.y - room.position.y))
	elif rect.position.y < room.position.y:
		page.scroll_vertical -= ceili(room.position.y - rect.position.y)
