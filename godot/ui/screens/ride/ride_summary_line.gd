extends RideWidget
## The plain screen's top line: the workout, its clocks and the intensity.


func key_of(d: Dictionary) -> String:
	return str([Format.span(d.get("elapsed")), Format.span(d.get("remaining")), d.get("intensity_percent")])


func paint() -> void:
	var base := px(29)
	write(Vector2(px(30), base), Format.text(setup, "title"), 14, Tokens.c("text"), "semibold")
	var groups := []
	if not live.is_empty():
		var time := Format.span(live.get("elapsed"))
		if setup.get("planned"):
			time += " / " + setup.planned.text
		groups.append(["WORKOUT" if setup.get("planned") else "ELAPSED", time])
		if live.get("remaining"):
			groups.append(["REMAINING", Format.span(live.remaining)])
		if setup.get("ftp_w"):
			groups.append(["FTP", Format.whole(setup.ftp_w, "W")])
		groups.append(["INTENSITY", "%s %%" % Format.whole(live.get("intensity_percent", 100))])
	var x := size.x - px(30)
	for i in range(groups.size() - 1, -1, -1):
		var w := write(Vector2(x, base), groups[i][1], 15, Tokens.c("text"), "regular", HORIZONTAL_ALIGNMENT_RIGHT)
		x -= w + px(8)
		var lw := write(Vector2(x, base), groups[i][0], 12, Tokens.c("muted"), "regular",
			HORIZONTAL_ALIGNMENT_RIGHT, 1)
		x -= lw + px(36)
	draw_rect(Rect2(0, size.y - 1, size.x, 1), Tokens.c("line"))
