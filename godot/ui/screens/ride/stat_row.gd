extends RideWidget
## Speed, distance, climbed metres and temperature, quietly: what there is.


func key_of(d: Dictionary) -> String:
	return str(_values(d))


func _values(d: Dictionary) -> Array:
	var list := []
	if d.get("speed_kmh") != null:
		list.append(["SPEED", Format.one_decimal(d.speed_kmh), "km/h"])
	if d.get("distance_m") != null:
		list.append(["DISTANCE", "%.1f" % (float(d.distance_m) / 1000.0), "km"])
	if d.get("climbed_m") != null:
		list.append(["CLIMBED", Format.whole(d.climbed_m), "m"])
	if d.get("temperature_c") != null:
		list.append(["TEMPERATURE", Format.one_decimal(d.temperature_c), "°C"])
	return list


func paint() -> void:
	draw_rect(Rect2(0, 0, size.x, 1), Tokens.c("line"))
	var list := _values(live)
	if list.is_empty():
		return
	var cell := size.x / maxf(list.size(), 4.0)
	for i in list.size():
		var x := cell * i + px(30)
		write(Vector2(x, px(25)), list[i][0], 12, Tokens.c("muted"), "regular", HORIZONTAL_ALIGNMENT_LEFT, 1)
		var w := write(Vector2(x, px(57)), list[i][1], 30, Tokens.c("text"))
		write(Vector2(x + w + px(8), px(57)), list[i][2], 13, Tokens.c("muted"))
