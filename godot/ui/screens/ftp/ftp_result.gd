extends "res://ui/screens/ride/summary_page.gd"
## The page after an FTP test: the summary, with the best stretch marked on the
## ride's chart, the zones an accepted update would give, and that update asked
## first.

const StretchMark := preload("res://ui/screens/ftp/stretch_mark.gd")

var _waiting: Array


func _init(end: Dictionary, ride: Dictionary, proposals: Array, has_fit: bool, narrow: bool,
		low: bool) -> void:
	_waiting = proposals
	super(end, ride, proposals, has_fit, narrow, low)


func _under_chart(box: Control, chart: Control, ride: Dictionary, low: bool) -> void:
	var stretch: Variant = ride.get("test_stretch")
	if chart and stretch is Dictionary:
		var plot := chart.get_child(0) as LineChart
		plot.headroom = StretchMark.HEADROOM
		plot.add_child(StretchMark.new(stretch))
	for proposal: Dictionary in _waiting:
		var zones: Array = proposal.get("power_zones_after", [])
		if not zones.is_empty():
			box.add_child(_zones(Format.text(proposal, "power_zones_after_text"), zones, low))


func _zones(heading: String, zones: Array, low: bool) -> Control:
	var table := GridContainer.new()
	table.columns = 3
	table.add_theme_constant_override("h_separation", 24)
	table.add_theme_constant_override("v_separation", 2 if low else 6)
	for zone: Dictionary in zones:
		table.add_child(UI.label("Z%d" % zone.zone, "SmallMuted"))
		table.add_child(UI.label(str(zone.name), "Small"))
		table.add_child(UI.label(str(zone.text), "SmallMuted"))
	var card := UI.card(heading, [table], 4 if low else 8)
	card.name = "ZonesAfter"
	return card


## The update the test led to is what is asked first.
func _right(end: Dictionary, ride: Dictionary, proposals: Array, has_fit: bool, low: bool) -> Control:
	var box := super(end, ride, proposals, has_fit, low)
	var at := 0
	for node: Node in box.get_children():
		if node is ProposalPanel:
			box.move_child(node, at)
			at += 1
	return box
