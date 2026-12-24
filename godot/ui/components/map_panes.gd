class_name MapPanes
extends Container
## A map beside something else, a world's picture or the figures of the road:
## the map is as wide as the road's shape asks, within limits, so that little
## plain paper stands beside a narrow one, and the other takes the rest.

const GAP := 12.0
## The narrowest a map gets, as a share of its height: its names need room.
const NARROWEST := 0.5

var _map: RouteMap
var _other: Control
var _widest := 0.5
var _map_first := false


## `widest` is the most of the row the map may take.
func _init(map: RouteMap, other: Control, widest := 0.5, map_first := false) -> void:
	_map = map
	_other = other
	_widest = widest
	_map_first = map_first
	add_child(map if map_first else other)
	add_child(other if map_first else map)


## The width of the map in a row of this size.
func map_width(row: Vector2) -> float:
	var most := (row.x - GAP) * _widest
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
	var left := wide if _map_first else rest
	fit_child_in_rect(_map if _map_first else _other, Rect2(0, 0, left, size.y))
	fit_child_in_rect(_other if _map_first else _map, Rect2(left + GAP, 0, size.x - left - GAP, size.y))
