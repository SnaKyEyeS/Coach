class_name DeviceStatus
extends PanelContainer
## The bar at the foot of every page: each device by its role with a dot that is
## full while it is connected, and where the sync stands.

const ROLES := {"trainer": "Trainer", "power_reference": "Power", "power": "Power",
	"heart_rate": "Heart rate", "cadence": "Cadence"}
const PROBLEMS := {"searching": "not seen yet", "lost": "lost", "silent": "no signal"}


class Dot extends Control:
	var colour: Color
	var hollow := false

	func _init(dot_colour: Color, is_hollow: bool, size_px := 8.0) -> void:
		colour = dot_colour
		hollow = is_hollow
		custom_minimum_size = Vector2(size_px, size_px)
		size_flags_vertical = Control.SIZE_SHRINK_CENTER
		size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		mouse_filter = Control.MOUSE_FILTER_IGNORE

	func _draw() -> void:
		Draw.dot(self, size / 2.0, custom_minimum_size.x / 2.0, colour, hollow)


static func dot_of(connection: Variant, size_px := 8.0) -> Dot:
	if connection == "connected":
		return Dot.new(Tokens.c("good"), false, size_px)
	if connection == "lost":
		return Dot.new(Tokens.c("bad"), false, size_px)
	if connection == "silent":
		return Dot.new(Tokens.c("warning"), false, size_px)
	return Dot.new(Tokens.c("muted"), true, size_px)


func _init(devices: Dictionary, sync_state: Dictionary) -> void:
	theme_type_variation = "Bare"
	var row := UI.flow(22)
	for entry in devices.get("status", []):
		var text: String = ROLES.get(entry.role, str(entry.role).capitalize())
		var device := Format.text(entry, "device")
		if device:
			text += " · " + device
		if not device:
			text += " · not set"
		elif PROBLEMS.has(entry.connection):
			text += ", " + PROBLEMS[entry.connection]
		row.add_child(UI.hbox(8, [dot_of(entry.connection), UI.label(text, "SmallMuted")]))
	if row.get_child_count() == 0:
		row.add_child(UI.label("No devices remembered", "SmallMuted"))
	UI.expand(row)
	var words := Format.text(sync_state, "status")
	var sync := UI.label("intervals.icu · " + words if words else "", "SmallMuted")
	sync.tooltip_text = Format.text(sync_state, "problem")
	sync.mouse_filter = Control.MOUSE_FILTER_PASS
	if sync.tooltip_text:
		sync.add_theme_color_override("font_color", Tokens.c("warning"))
	row.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	sync.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var margin := UI.margin(UI.hbox(22, [row, sync]), 24, 6)
	margin.custom_minimum_size.y = Tokens.STATUS_BAR - 1
	add_child(UI.vbox(0, [UI.rule(), margin]))
