extends RideWidget
## The other numbers of the plain screen, quietly: speed, distance, climbed
## metres, temperature and what a road adds, what there is.

## [caption, value, unit] and, for the gradient, the colour of its mark.
var cells: Array = []


func tell(list: Array) -> void:
	if list != cells:
		cells = list
		queue_redraw()


func paint() -> void:
	draw_rect(Rect2(0, 0, size.x, 1), Tokens.c("line"))
	if cells.is_empty():
		return
	var cell := size.x / maxf(cells.size(), 4.0)
	for i in cells.size():
		var x := cell * i + px(30)
		write(Vector2(x, px(25)), cells[i][0], 12, Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
		if cells[i].size() > 3:
			Draw.rounded(self, Rect2(x, px(36), px(10), px(22)), cells[i][3], px(4))
			x += px(18)
		var w := write(Vector2(x, px(57)), cells[i][1], 30, Tokens.c("text"))
		write(Vector2(x + w + px(8), px(57)), cells[i][2], 13, Tokens.c("muted"))
