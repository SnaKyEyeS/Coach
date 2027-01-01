extends RideWidget
## The plain screen's top line: the workout, its clocks and the intensity.

var title := ""
## [caption, value] from the left.
var groups: Array = []


func tell(name_of: String, list: Array) -> void:
	if name_of != title or list != groups:
		title = name_of
		groups = list
		queue_redraw()


func paint() -> void:
	var base := px(29)
	write(Vector2(px(30), base), title, 14, Tokens.c("text"), "semibold")
	var x := size.x - px(30)
	for i in range(groups.size() - 1, -1, -1):
		var w := write(Vector2(x, base), groups[i][1], 15, Tokens.c("text"), "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		x -= w + px(8)
		var lw := write(Vector2(x, base), groups[i][0], 12, Tokens.c("muted"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT, 1)
		x -= lw + px(36)
	draw_rect(Rect2(0, size.y - 1, size.x, 1), Tokens.c("line"))
