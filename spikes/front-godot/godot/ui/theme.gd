class_name UI
## Colours, fonts and small helpers shared by the views.

const BG := Color("212121")
const PANEL := Color("262626")
const LINE := Color("2e3440")
const LINE2 := Color("4c566a")
const INK := Color("eceff4")
const INK2 := Color("c3cad6")
const MUTED := Color("9aa1ad")
const ACCENT := Color("88c0d0")
const ON_ACCENT := Color("1b1e24")
const GOOD := Color("a3be8c")
const ZONES: Array[Color] = [Color("8b919b"), Color("81a1c1"), Color("a3be8c"),
	Color("ebcb8b"), Color("d08770"), Color("bf616a"), Color("b48ead")]

static var fonts := {}
static var theme: Theme


## `aa`: "gray" or "lcd"; `hinting`: "none", "light" or "normal".
static func setup(aa: String, hinting: String, msdf: bool) -> void:
	for weight in ["Regular", "Medium", "SemiBold"]:
		var f := FontFile.new()
		f.load_dynamic_font("res://fonts/IBMPlexSans-%s.ttf" % weight)
		f.antialiasing = TextServer.FONT_ANTIALIASING_LCD if aa == "lcd" else TextServer.FONT_ANTIALIASING_GRAY
		f.hinting = {"none": TextServer.HINTING_NONE, "light": TextServer.HINTING_LIGHT, "normal": TextServer.HINTING_NORMAL}[hinting]
		f.subpixel_positioning = TextServer.SUBPIXEL_POSITIONING_AUTO
		f.multichannel_signed_distance_field = msdf
		fonts[weight] = f
	theme = Theme.new()
	theme.default_font = fonts.Regular
	theme.default_font_size = 14
	theme.set_color("font_color", "Label", INK)
	theme.set_stylebox("panel", "PanelContainer", box(Color.TRANSPARENT, LINE, 10, 18))
	for state in ["normal", "hover", "pressed", "focus"]:
		var fill := Color.TRANSPARENT
		if state == "hover":
			fill = Color(1, 1, 1, 0.05)
		elif state == "pressed":
			fill = LINE
		var sb := box(fill, LINE2, 8, 0)
		sb.content_margin_left = 14
		sb.content_margin_right = 14
		sb.content_margin_top = 8
		sb.content_margin_bottom = 8
		if state == "focus":
			sb = box(Color.TRANSPARENT, ACCENT, 8, 0, 2)
		theme.set_stylebox(state, "Button", sb)
	for c in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color"]:
		theme.set_color(c, "Button", INK)
	var edit := box(BG, LINE2, 8, 0)
	edit.content_margin_left = 14
	edit.content_margin_right = 14
	theme.set_stylebox("normal", "LineEdit", edit)
	theme.set_stylebox("focus", "LineEdit", box(Color.TRANSPARENT, ACCENT, 8, 0, 2))
	theme.set_color("font_color", "LineEdit", INK)
	theme.set_color("font_placeholder_color", "LineEdit", MUTED)
	theme.set_color("caret_color", "LineEdit", INK)
	theme.set_font("normal_font", "RichTextLabel", fonts.Regular)
	theme.set_font("bold_font", "RichTextLabel", fonts.SemiBold)
	theme.set_font_size("normal_font_size", "RichTextLabel", 14)
	theme.set_font_size("bold_font_size", "RichTextLabel", 14)
	theme.set_color("default_color", "RichTextLabel", INK)
	theme.set_constant("line_separation", "RichTextLabel", 3)


static func box(fill: Color, edge: Color, radius: int, pad: int, width := 1) -> StyleBoxFlat:
	var sb := StyleBoxFlat.new()
	sb.bg_color = fill
	sb.border_color = edge
	sb.set_border_width_all(width if edge.a > 0 else 0)
	sb.set_corner_radius_all(radius)
	sb.set_content_margin_all(pad)
	sb.anti_aliasing = true
	return sb


static func label(text: String, size := 14, colour := INK, weight := "Regular") -> Label:
	var l := Label.new()
	l.text = text
	l.add_theme_font_override("font", fonts[weight])
	l.add_theme_font_size_override("font_size", size)
	l.add_theme_color_override("font_color", colour)
	return l


## Small upper-case heading.
static func caps(text: String, size := 12) -> Label:
	var l := label(text.to_upper(), size, MUTED)
	l.add_theme_font_override("font", tracked("Regular", 1))
	return l


static var _tracked := {}


static func tracked(weight: String, spacing: int) -> FontVariation:
	var key := "%s%d" % [weight, spacing]
	if not _tracked.has(key):
		var v := FontVariation.new()
		v.base_font = fonts[weight]
		v.spacing_glyph = spacing
		_tracked[key] = v
	return _tracked[key]


static func wrap(l: Label) -> Label:
	l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	l.custom_minimum_size.x = 10
	return l


static func vbox(gap: int, children: Array = []) -> VBoxContainer:
	var b := VBoxContainer.new()
	b.add_theme_constant_override("separation", gap)
	for c in children:
		b.add_child(c)
	return b


static func hbox(gap: int, children: Array = []) -> HBoxContainer:
	var b := HBoxContainer.new()
	b.add_theme_constant_override("separation", gap)
	for c in children:
		b.add_child(c)
	return b


static func margin(child: Control, x: int, y: int) -> MarginContainer:
	var m := MarginContainer.new()
	for side in ["left", "right"]:
		m.add_theme_constant_override("margin_" + side, x)
	for side in ["top", "bottom"]:
		m.add_theme_constant_override("margin_" + side, y)
	m.add_child(child)
	return m


static func clock(seconds: float) -> String:
	var s := int(ceil(seconds))
	return "%d:%02d" % [s / 60, s % 60]


static func hours(seconds: float) -> String:
	var m := int(round(seconds / 60.0))
	return "%d h %02d" % [m / 60, m % 60]


## Text with its baseline at `at`; returns the advance.
static func text(on: CanvasItem, at: Vector2, s: String, size: int, colour := INK, weight := "Regular",
		align := HORIZONTAL_ALIGNMENT_LEFT, spacing := 0) -> float:
	var f: Font = fonts[weight] if spacing == 0 else tracked(weight, spacing)
	var w := f.get_string_size(s, HORIZONTAL_ALIGNMENT_LEFT, -1, size).x
	var x := at.x
	if align == HORIZONTAL_ALIGNMENT_CENTER:
		x -= w / 2.0
	elif align == HORIZONTAL_ALIGNMENT_RIGHT:
		x -= w
	on.draw_string(f, Vector2(round(x), round(at.y)), s, HORIZONTAL_ALIGNMENT_LEFT, -1, size, colour)
	return w


## Workout profile. `bars` as the core gives them; heights relative to 100 % FTP.
static func profile(on: CanvasItem, rect: Rect2, bars: Array, gap := 2.0, radius := 2, scale_percent := 100.0) -> void:
	var total := 0.0
	for b in bars:
		total += b.s
	if total <= 0.0:
		return
	var free := rect.size.x - gap * (bars.size() - 1)
	var x := rect.position.x
	for b in bars:
		var w: float = free * b.s / total
		var h0: float = rect.size.y * minf(b.from / scale_percent, 1.0)
		var h1: float = rect.size.y * minf(b.to / scale_percent, 1.0)
		var bottom := rect.end.y
		var colour: Color = ZONES[b.zone]
		if absf(h0 - h1) < 0.5:
			var sb := box(colour, Color.TRANSPARENT, radius, 0)
			on.draw_style_box(sb, Rect2(x, bottom - h0, w, h0))
		else:
			on.draw_colored_polygon(PackedVector2Array([Vector2(x, bottom), Vector2(x, bottom - h0),
				Vector2(x + w, bottom - h1), Vector2(x + w, bottom)]), colour)
		x += w + gap
