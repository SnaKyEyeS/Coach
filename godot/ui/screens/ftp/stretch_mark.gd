extends Control
## The best stretch of a test, marked over the ride's chart, with the core's
## words for it. `stretch` is `ride_review.ride.test_stretch`.

const SIZE := 12
const PAD := 6.0
## What the chart keeps free of its lines at the top, for the words.
const HEADROOM := 28.0

var stretch: Dictionary


func _init(given: Dictionary) -> void:
	stretch = given
	name = "Stretch"
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_preset(Control.PRESET_FULL_RECT)
	resized.connect(queue_redraw)


func _draw() -> void:
	# The chart's own baseline.
	var base := size.y - 10.0
	var left := size.x * float(stretch.from)
	var right := size.x * float(stretch.to)
	var accent := Tokens.c("accent")
	draw_rect(Rect2(left, 0, right - left, base), Color(accent, 0.14))
	draw_rect(Rect2(left, 0, right - left, 2), accent)
	var words := str(stretch.text)
	var wide := Draw.width(words, SIZE) + 2 * PAD
	# Over the middle of the stretch, and inside the chart.
	var at := clampf((left + right - wide) / 2.0, 0.0, maxf(size.x - wide, 0.0))
	Draw.rounded(self, Rect2(at, 4, wide, 20), Tokens.c("card"), 6, Tokens.c("line"))
	Draw.text(self, Vector2(at + PAD, 18), words, SIZE, Tokens.c("text"))
