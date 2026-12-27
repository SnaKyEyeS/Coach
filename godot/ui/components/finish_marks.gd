extends RefCounted
## The marks of a race's finish, the same wherever they are drawn: the flamme
## rouge's small red triangle and the chequered flag of the line. In pixels.

## The red of the flamme rouge, the same in both themes: it is the flag's colour.
const FLAMME := Color("e5402e")
const LIGHT := Color("f4f1e6")
const DARK := Color("14181d")
## Squares of the chequered mark, across and down.
const SQUARES := 3


## A triangle that hangs point down, `wide` across the top and as high as that
## times 0.9, its top edge centred on `top`.
static func triangle(canvas: CanvasItem, top: Vector2, wide: float) -> void:
	var half := wide / 2.0
	canvas.draw_colored_polygon(PackedVector2Array([top + Vector2(-half, 0), top + Vector2(half, 0),
		top + Vector2(0, wide * 0.9)]), FLAMME)


## A chequered rectangle of `squares` by `squares` over `area`.
static func chequers(canvas: CanvasItem, area: Rect2, across := SQUARES, down := SQUARES) -> void:
	var cell := Vector2(area.size.x / across, area.size.y / down)
	for row in down:
		for column in across:
			var at := area.position + Vector2(cell.x * column, cell.y * row)
			canvas.draw_rect(Rect2(at, cell), LIGHT if (row + column) % 2 == 0 else DARK)
