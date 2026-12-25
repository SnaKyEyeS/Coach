class_name MapPanes
extends Container
## A world's picture and, on its right, its map: the map is as wide as the
## road's shape asks, within limits, so that little plain paper stands beside a
## narrow one, and the picture takes the rest.

const GAP := 12.0
## The narrowest a map gets, as a share of its height: its names need room.
const NARROWEST := 0.5
## The most of the row the map takes.
const WIDEST := 0.5

var _map: RouteMap
var _other: Control


func _init(map: RouteMap, other: Control) -> void:
	_map = map
	_other = other
	add_child(other)
	add_child(map)


## A world's picture, to stand beside its map.
static func picture(texture: Texture2D) -> TextureRect:
	var view := TextureRect.new()
	view.name = "Picture"
	view.texture = texture
	view.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	view.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	view.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	view.custom_minimum_size.x = 80
	return view


## The width of the map in a row of this size.
func map_width(row: Vector2) -> float:
	var most := (row.x - GAP) * WIDEST
	return clampf(_map.width_for(row.y), minf(row.y * NARROWEST, most), most)


func _get_minimum_size() -> Vector2:
	var other := _other.get_combined_minimum_size()
	var map := _map.get_combined_minimum_size()
	return Vector2(other.x + map.x + GAP, maxf(other.y, map.y))


func _notification(what: int) -> void:
	if what != NOTIFICATION_SORT_CHILDREN:
		return
	var wide := roundf(map_width(size))
	var rest := size.x - GAP - wide
	fit_child_in_rect(_other, Rect2(0, 0, rest, size.y))
	fit_child_in_rect(_map, Rect2(rest + GAP, 0, wide, size.y))
