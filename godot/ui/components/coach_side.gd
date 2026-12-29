class_name CoachSide
extends Container
## The screen's place and, over its right edge, the coach's drawer. The screen
## always has the whole place: the drawer lies over it and slides in and out.
## Nothing is dimmed, and the screen is used where it shows.

## How long it takes to slide in or out.
const SLIDE_S := 0.15

## The screen goes in here.
var page := MarginContainer.new()
var panel: Control
## 0 makes it come and go at once (tests and captures).
var slide_s := SLIDE_S
var _open := false
## Whether something is being carried over the page: it is out of the way then.
var _aside := false
## How much of the drawer is in: 0 to 1.
var _in := 0.0
var _slide: Tween


func _init(shown: Control) -> void:
	panel = shown
	panel.visible = false
	# The shadow ends at the bars above and below.
	clip_contents = true
	add_child(page)
	add_child(panel)
	page.minimum_size_changed.connect(update_minimum_size)


func show_pane(on: bool) -> void:
	if on == _open:
		return
	_open = on
	if _slide:
		_slide.kill()
	if on:
		panel.visible = not _aside
	var to := 1.0 if on else 0.0
	if slide_s <= 0.0 or not is_inside_tree():
		_slide_to(to)
		panel.visible = on and not _aside
		return
	# What leaves no longer has the keyboard.
	var focus := get_viewport().gui_get_focus_owner()
	if not on and focus and panel.is_ancestor_of(focus):
		focus.release_focus()
	_slide = create_tween()
	_slide.tween_method(_slide_to, _in, to, slide_s).set_trans(Tween.TRANS_QUAD).set_ease(Tween.EASE_OUT)
	if not on:
		_slide.tween_callback(func() -> void: panel.visible = false)


## Takes the drawer out of the way at once, and puts it back: it stays open to
## all but the eye and the pointer.
func set_aside(on: bool) -> void:
	_aside = on
	panel.visible = _open and not on


func _slide_to(share: float) -> void:
	_in = share
	queue_sort()


func _get_minimum_size() -> Vector2:
	return page.get_combined_minimum_size()


func _notification(what: int) -> void:
	if what != NOTIFICATION_SORT_CHILDREN:
		return
	fit_child_in_rect(page, Rect2(Vector2.ZERO, size))
	var wide := minf(Tokens.COACH_WIDTH, size.x - Tokens.SPACE.xl)
	fit_child_in_rect(panel, Rect2(size.x - wide * _in, 0, wide, size.y))
