class_name ProfileStrip
extends RideWidget
## The workout's profile with where the ride is. Between two snapshots the mark
## moves evenly from the older place to the newer; it never runs ahead of them.

## Fade what is behind the mark (the plain ride screen).
var fades := false
var _position := -1.0
var _from := 0.0
var _to := 0.0
var _since := 0.0
var _over := 0.0
var _last_at := 0


func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_process(false)


func key_of(d: Dictionary) -> String:
	return str(d.get("step"))


func show_live(snapshot: Dictionary) -> void:
	var now := Time.get_ticks_msec()
	var target := float(snapshot.get("strip_position", 0.0))
	var interval := clampf((now - _last_at) / 1000.0, 0.0, 1.0)
	_last_at = now
	if not is_equal_approx(target, _to) or _position < 0.0:
		var smooth: bool = _position >= 0.0 and target > _position and target - _position < 0.02 \
			and snapshot.get("progress") == "riding"
		_from = _position if smooth else target
		_to = target
		_position = _from
		_since = 0.0
		_over = interval
		set_process(smooth and interval > 0.0)
		queue_redraw()
	super(snapshot)


func mark() -> float:
	return _position


func _process(delta: float) -> void:
	_since += delta
	var share := minf(_since / maxf(_over, 1e-3), 1.0)
	var before := _position
	_position = lerpf(_from, _to, share)
	if share >= 1.0:
		set_process(false)
	# Redraw only when the mark has moved by a part of a pixel that shows.
	if absf(_position - before) * size.x > 0.05 or share >= 1.0:
		queue_redraw()


func paint() -> void:
	var list: Array = setup.get("strip", [])
	if list.is_empty():
		return
	Draw.blocks(self, Rect2(Vector2.ZERO, size), list, px(2), px(2), _position if fades else -1.0, 0.4)
	if _position >= 0.0:
		var x := size.x * clampf(_position, 0.0, 1.0)
		draw_rect(Rect2(x - px(1), -px(3), maxf(px(2), 1.0), size.y + px(3)), Tokens.c("text"))
