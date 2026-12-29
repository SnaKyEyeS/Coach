class_name WorkingDots
extends Control
## Three small dots in a wave while something is being made, as at the corner of
## the top bar's "Coach".

const RADIUS := 2.5
const STEP := 8.0


func _init() -> void:
	custom_minimum_size = Vector2(2.0 * STEP + 2.0 * RADIUS, 14)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


func _process(_delta: float) -> void:
	if is_visible_in_tree():
		queue_redraw()


func _draw() -> void:
	var phase := TopBar.held_phase if TopBar.held_phase >= 0.0 \
		else fposmod(Time.get_ticks_msec() / 1000.0 / Tokens.WAVE_S, 1.0)
	var ink := Tokens.c("accent")
	for i in 3:
		var up := TopBar.lift(i, phase)
		Draw.dot(self, Vector2(RADIUS + i * STEP, size.y / 2.0 + 1.0 - 2.5 * up), RADIUS,
			Color(ink, 0.45 + 0.55 * up))
