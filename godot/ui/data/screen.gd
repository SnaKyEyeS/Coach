class_name Screen
extends MarginContainer
## A page of the interface. To add one: extend this, name the areas it reads in
## `watched`, make its controls from their content in `compose`, and register it
## in `Shell.SCREENS`. It is made anew when one of its areas changes, when it
## crosses a layout width, and when the theme changes, so it keeps nothing of
## its own that a rebuild may not lose. What has the keyboard (`focus_key` meta)
## and how far pages are scrolled (`scroll_key` meta) survive.

var core: CoreProxy
var shell: Shell
var args := {}
var _layout := ""
var _pending := false


func setup(with_core: CoreProxy, in_shell: Shell, with_args := {}) -> Screen:
	core = with_core
	shell = in_shell
	args = with_args
	return self


func _ready() -> void:
	core.changed.connect(_on_changed)
	resized.connect(_on_resized)
	_layout = layout_key()
	refresh()


## The areas of the core this screen draws.
func watched() -> Array[String]:
	return []


## The controls of the screen as things are now.
func compose() -> Control:
	return Control.new()


## Which of its layouts fits the width.
func layout_key() -> String:
	return ""


## What Escape does when nothing is open above the screen.
func escape() -> void:
	pass


## A key pressed with nothing open above the screen; true if the screen took it.
func handle_key(_key: InputEventKey) -> bool:
	return false


## Whether leaving has to wait, as for what is not saved: the screen then asks,
## and calls `then` if the rider goes.
func holds_back(_then: Callable) -> bool:
	return false


## A control for the right end of the top bar.
func top_bar_extra() -> Control:
	return null


func _on_changed(area: String) -> void:
	if area in watched():
		queue_refresh()


func _on_resized() -> void:
	var key := layout_key()
	if key != _layout:
		_layout = key
		queue_refresh()


## Refreshes once at the end of this frame, however often it is asked.
func queue_refresh() -> void:
	if not _pending:
		_pending = true
		refresh.call_deferred()


func refresh() -> void:
	_pending = false
	if not is_inside_tree():
		return
	# A rebuild would take an open list away from under the pointer; it waits.
	for list: OptionButton in find_children("*", "OptionButton", true, false):
		if list.get_popup().visible:
			if not list.get_popup().popup_hide.is_connected(queue_refresh):
				list.get_popup().popup_hide.connect(queue_refresh, CONNECT_DEFERRED)
			return
	var held := KeptFocus.hold(self)
	var scrolls := {}
	for node in find_children("*", "ScrollContainer", true, false):
		if node.has_meta("scroll_key"):
			var scroll := node as ScrollContainer
			scrolls[node.get_meta("scroll_key")] = [scroll.scroll_horizontal, scroll.scroll_vertical]
	UI.clear(self)
	add_child(compose())
	KeptFocus.give_back(self, held)
	for node in find_children("*", "ScrollContainer", true, false):
		if scrolls.has(node.get_meta("scroll_key", "")):
			_restore_scroll.call_deferred(node, scrolls[node.get_meta("scroll_key")])


func _restore_scroll(node: ScrollContainer, to: Array) -> void:
	if is_instance_valid(node):
		node.scroll_horizontal = to[0]
		node.scroll_vertical = to[1]
