class_name CoachSide
extends Container
## The screen's place and, over its right edge, the coach's drawer. The screen
## always has the whole place: the drawer lies over it and slides in and out.
## Nothing is dimmed, and the screen is used where it shows.
##
## The drawer is made wider by dragging its left edge: from `Tokens.COACH_WIDTH`,
## which it has by itself, to `WIDEST` of the window. The width the rider chose
## stays when a smaller window allows less. The core keeps it between starts: it
## is told here (`set_width`), and says what the rider chose by `width_chosen`
## and `width_reset`.

## The rider has dragged the drawer to this width and let go.
signal width_chosen(width: int)
## The rider wants the width it has by itself.
signal width_reset

## The setting of the core's that keeps the width.
const SETTING := "interface.coach_width"
## How long it takes to slide in or out.
const SLIDE_S := 0.15
## The most of the window the drawer is dragged to.
const WIDEST := 2.0 / 3.0

## The screen goes in here.
var page := MarginContainer.new()
var panel: Control
var grip := EdgeGrip.new()
## The width the rider chose, and the one of it that the core was last heard or
## told to keep.
var _chosen := float(Tokens.COACH_WIDTH)
var _kept := float(Tokens.COACH_WIDTH)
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
	grip.visible = false
	add_child(grip)
	panel.visibility_changed.connect(func() -> void: grip.visible = panel.visible)
	grip.moved.connect(func(x: float) -> void: _choose(size.x - x))
	grip.released.connect(func() -> void:
		if _chosen != _kept:
			_kept = _chosen
			width_chosen.emit(int(_chosen)))
	grip.reset.connect(func() -> void:
		_chosen = Tokens.COACH_WIDTH
		_kept = _chosen
		queue_sort()
		width_reset.emit())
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


## The width the core keeps; 0 for none chosen. It is held to the window only as
## it is shown. While the edge is held, the hand has the say.
func set_width(kept: int) -> void:
	if grip.is_held():
		return
	_chosen = maxf(kept, Tokens.COACH_WIDTH)
	_kept = _chosen
	queue_sort()


## How wide the drawer is in this window.
func pane_width() -> float:
	return minf(_held(_chosen), size.x - Tokens.SPACE.xl)


func _held(wide: float) -> float:
	return clampf(wide, Tokens.COACH_WIDTH, maxf(Tokens.COACH_WIDTH, floorf(size.x * WIDEST)))


func _choose(wide: float) -> void:
	_chosen = roundf(_held(wide))
	queue_sort()


func _slide_to(share: float) -> void:
	_in = share
	queue_sort()


func _get_minimum_size() -> Vector2:
	return page.get_combined_minimum_size()


func _notification(what: int) -> void:
	if what != NOTIFICATION_SORT_CHILDREN:
		return
	fit_child_in_rect(page, Rect2(Vector2.ZERO, size))
	var wide := pane_width()
	var left := size.x - wide * _in
	fit_child_in_rect(panel, Rect2(left, 0, wide, size.y))
	fit_child_in_rect(grip, Rect2(left - EdgeGrip.WIDE / 2.0, 0, EdgeGrip.WIDE, size.y))
