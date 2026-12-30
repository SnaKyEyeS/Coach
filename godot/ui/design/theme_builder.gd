class_name ThemeBuilder
## Makes the Godot `Theme` of the whole interface from the tokens. Views choose a
## look with `theme_type_variation`, never with style boxes of their own.
##
## Label variations: Caps, Muted, Small, SmallMuted, Tiny, TinyMuted, Soft,
## Lead, Subtitle, Title, H2, H1, Accent.
## Button variations: (plain Button is the secondary button), Primary, Quiet, OnMap,
## Nav, NavCurrent, CoachOpen, PageTitle, PageTitleCurrent, Pill, Segment, SegmentOn, Field,
## Back, Entry, EntryWarning.
## Panel variations: Card, CardAccent, Well, Bubble, Panel, Modal, Banner, Float,
## PlanBox, PlanBoxFollowed.


static func build() -> Theme:
	var theme := Theme.new()
	theme.default_font = Fonts.face("regular")
	theme.default_font_size = Tokens.size("body")
	_labels(theme)
	_buttons(theme)
	_panels(theme)
	_inputs(theme)
	_scroll(theme)
	return theme


static func box(fill: Color, edge := Color.TRANSPARENT, radius := 8, width := 1) -> StyleBoxFlat:
	var style := StyleBoxFlat.new()
	# Antialiasing blends towards the other colour even where that is not seen,
	# and `Color.TRANSPARENT` is white: a clear part takes its neighbour's hue.
	style.bg_color = fill if fill.a > 0.0 else Color(edge, 0.0)
	style.draw_center = fill.a > 0.0
	if edge.a == 0.0:
		edge = Color(fill, 0.0)
	style.border_color = edge
	style.set_border_width_all(width if edge.a > 0.0 else 0)
	style.set_corner_radius_all(radius)
	style.anti_aliasing = true
	return style


static func pad(style: StyleBox, x: float, y: float) -> StyleBox:
	style.content_margin_left = x
	style.content_margin_right = x
	style.content_margin_top = y
	style.content_margin_bottom = y
	return style


## The 2 px accent outline, 2 px away from what has the keyboard.
static func focus_ring(radius: int) -> StyleBoxFlat:
	var ring := box(Color.TRANSPARENT, Tokens.c("accent"), radius + 2, 2)
	ring.set_expand_margin_all(3)
	return ring


## A field's ring lies on its own edge: a field that has the keyboard is no
## taller than the button beside it.
static func field_ring(radius: int) -> StyleBoxFlat:
	var ring := focus_ring(radius)
	ring.set_corner_radius_all(radius)
	ring.set_expand_margin_all(0)
	return ring


static func _labels(theme: Theme) -> void:
	theme.set_color("font_color", "Label", Tokens.c("text"))
	theme.set_constant("line_spacing", "Label", 3)
	# name: size token, colour token, weight
	var variations := {
		"Muted": ["body", "muted", "regular"],
		"Soft": ["body", "text_soft", "regular"],
		"Small": ["small", "text", "regular"],
		"SmallMuted": ["small", "muted", "regular"],
		"Tiny": ["tiny", "text", "regular"],
		"TinyMuted": ["tiny", "muted", "regular"],
		"Lead": ["lead", "text", "medium"],
		"Subtitle": ["subtitle", "text", "medium"],
		"Title": ["title", "text", "medium"],
		"H2": ["h2", "text", "medium"],
		"H1": ["h1", "text", "medium"],
		"Brand": ["subtitle", "text", "semibold"],
		# What holds now, among its like.
		"Accent": ["small", "accent", "medium"],
	}
	for name in variations:
		var v: Array = variations[name]
		theme.set_type_variation(name, "Label")
		theme.set_font_size("font_size", name, Tokens.size(v[0]))
		theme.set_color("font_color", name, Tokens.c(v[1]))
		theme.set_font("font", name, Fonts.face(v[2]))
	theme.set_type_variation("Caps", "Label")
	theme.set_font_size("font_size", "Caps", Tokens.size("tiny"))
	theme.set_color("font_color", "Caps", Tokens.c("muted"))
	theme.set_font("font", "Caps", Fonts.tracked("regular", 1))


static func _button(theme: Theme, type: String, looks: Dictionary, ink: Color, ink_hover: Color,
		x: float, weight := "regular") -> void:
	if type != "Button":
		theme.set_type_variation(type, "Button")
	var radius: int = looks.get("radius", 8)
	var edge: Color = looks.get("edge", Color.TRANSPARENT)
	for state in ["normal", "hover", "pressed", "disabled", "hover_pressed"]:
		var fill: Color = looks.get(state, looks.get("normal", Color.TRANSPARENT))
		var line := edge
		if state == "disabled":
			fill.a *= 0.4
			line.a *= 0.5
		theme.set_stylebox(state, type, pad(box(fill, line, radius), x, 4))
	theme.set_stylebox("focus", type, focus_ring(radius))
	for item in ["font_color", "font_focus_color"]:
		theme.set_color(item, type, ink)
	for item in ["font_hover_color", "font_pressed_color", "font_hover_pressed_color"]:
		theme.set_color(item, type, ink_hover)
	theme.set_color("font_disabled_color", type, Color(ink, 0.45))
	theme.set_font("font", type, Fonts.face(weight))
	theme.set_font_size("font_size", type, Tokens.size("body"))


static func _buttons(theme: Theme) -> void:
	var text := Tokens.c("text")
	var muted := Tokens.c("muted")
	var wash := Color(text, 0.06)
	var press := Color(text, 0.11)
	_button(theme, "Button", {"edge": Tokens.c("line_strong"), "hover": wash, "pressed": press}, text, text, 16)
	_button(theme, "Primary", {"normal": Tokens.c("accent"), "hover": Tokens.c("accent_hover"),
		"pressed": Tokens.c("accent_hover")}, Tokens.c("on_accent"), Tokens.c("on_accent"), 16, "semibold")
	_button(theme, "Quiet", {"radius": 6, "hover": wash, "pressed": press}, muted, text, 12)
	_button(theme, "Nav", {"radius": 6, "hover": wash, "pressed": press}, muted, text, 14)
	_button(theme, "NavCurrent", {"radius": 6, "normal": Tokens.c("card_head"),
		"hover": Tokens.c("card_head")}, text, text, 14, "medium")
	# The coach's button while his drawer is open: held down.
	_button(theme, "CoachOpen", {"normal": Tokens.c("card_head"), "hover": Tokens.c("card_head"),
		"pressed": Tokens.c("card_head")}, text, text, 16, "medium")
	_page_titles(theme)
	_mark_buttons(theme, wash, press)
	# A step in the editor's list: flat, the chosen one marked.
	_button(theme, "StepRow", {"radius": 6, "hover": wash, "pressed": press}, text, text, 0)
	_button(theme, "StepRowChosen", {"radius": 6, "edge": Tokens.c("accent"), "normal": Tokens.c("card_head"),
		"hover": Tokens.c("card_head")}, text, text, 0)
	_button(theme, "Pill", {"radius": 22, "edge": Tokens.c("line"), "hover": wash, "pressed": press},
		Tokens.c("text_soft"), text, 12)
	theme.set_font_size("font_size", "Pill", Tokens.size("small"))
	_button(theme, "Segment", {"radius": 0, "hover": wash, "pressed": press}, muted, text, 16)
	_button(theme, "SegmentOn", {"radius": 0, "normal": Tokens.c("card_head")}, text, text, 16, "medium")
	_button(theme, "Field", {"edge": Tokens.c("line_strong"), "normal": Tokens.c("panel"),
		"hover": Tokens.c("panel"), "pressed": press}, muted, muted, 14)
	# A list that opens: what it holds is read, not a hint.
	_button(theme, "Dropdown", {"edge": Tokens.c("line_strong"), "normal": Tokens.c("panel"),
		"hover": Tokens.c("panel"), "pressed": press}, text, text, 14)
	_button(theme, "Back", {"radius": 6, "hover": wash}, muted, text, 0)
	# A row of a menu, and one that takes something away.
	_button(theme, "Entry", {"radius": 6, "hover": wash, "pressed": press}, text, text, 12)
	var warning := Tokens.c("bad_text")
	_button(theme, "EntryWarning", {"radius": 6, "hover": wash, "pressed": press}, warning, warning, 12)
	# Lies over a map that opens large: nothing to see but, with the keyboard,
	# a ring inside its edge.
	_button(theme, "Cover", {"radius": 6}, text, text, 0)
	theme.set_stylebox("focus", "Cover", box(Color.TRANSPARENT, Tokens.c("accent"), 6, 2))
	# A small button on a map of the streets: opaque, to be read on any ground.
	_button(theme, "OnMap", {"radius": 6, "edge": Tokens.c("line_strong"), "normal": Tokens.c("panel"),
		"hover": Tokens.c("card_head"), "pressed": Tokens.c("card_head")}, text, text, 10)
	# A small way elsewhere at the head of a card.
	_button(theme, "Link", {"radius": 6, "hover": wash}, Tokens.c("accent"), text, 6)
	# A card or a row that stands for one of several to choose.
	_button(theme, "Choice", {"edge": Tokens.c("line"), "normal": Tokens.c("card"),
		"hover": Tokens.c("card_hover")}, text, text, 0)
	_button(theme, "ChoiceChosen", {"edge": Tokens.c("accent"), "normal": Tokens.c("today"),
		"hover": Tokens.c("today")}, text, text, 0)
	for state in ["normal", "hover", "pressed", "hover_pressed"]:
		(theme.get_stylebox(state, "ChoiceChosen") as StyleBoxFlat).set_border_width_all(2)


## The button around the app's mark: its fill and its rings have the outline of
## the mark, which is the button's size.
static func _mark_buttons(theme: Theme, wash: Color, press: Color) -> void:
	var radius := Logo.corner(Tokens.BAR_BUTTON)
	for type: String in ["Mark", "MarkCurrent"]:
		var current := type == "MarkCurrent"
		var looks := {"radius": radius, "hover": wash, "pressed": press}
		if current:
			looks = {"radius": radius, "normal": Tokens.c("card_head")}
		_button(theme, type, looks, Tokens.c("text"), Tokens.c("text"), 0)
		# No gap: the ring's inner edge is the outline itself.
		var ring := box(Color.TRANSPARENT, Tokens.c("accent"), radius + 2, 2)
		ring.set_expand_margin_all(2)
		theme.set_stylebox("focus", type, ring)


## The names that stand as a page's title and switch between pages: no box, only
## a line under the current one.
static func _page_titles(theme: Theme) -> void:
	for is_current: bool in [true, false]:
		var type := "PageTitleCurrent" if is_current else "PageTitle"
		var ink := Tokens.c("text" if is_current else "muted")
		_button(theme, type, {"radius": 4}, ink, Tokens.c("text"), 0, "medium")
		theme.set_font_size("font_size", type, Tokens.size("h2"))
		for state in ["normal", "hover", "pressed", "hover_pressed"]:
			var line := box(Color.TRANSPARENT, Color.TRANSPARENT, 0)
			line.draw_center = false
			if is_current:
				line.border_color = Tokens.c("accent")
				line.border_width_bottom = 2
			# Nothing above: the words stand where a title's do.
			pad(line, 0, 0)
			line.content_margin_bottom = 4
			theme.set_stylebox(state, type, line)


static func _panels(theme: Theme) -> void:
	var clear := Color.TRANSPARENT
	# A box's padding is counted from the outside, so the line is added to it.
	var card: int = Tokens.PADDING.card + 1
	var roomy: int = Tokens.PADDING.roomy + 1
	var dialog: int = Tokens.PADDING.dialog
	var inset: int = Tokens.PADDING.inset
	# name: fill, edge, radius, horizontal and vertical padding
	var panels := {
		"Card": [clear, Tokens.c("line"), 10, card, card],
		"CardRoomy": [clear, Tokens.c("line"), 10, roomy, roomy],
		"CardAccent": [clear, Tokens.c("accent"), 10, roomy, roomy],
		"Well": [Tokens.c("bg"), Tokens.c("line_strong"), 10, inset, inset],
		"Effort": [clear, Tokens.c("line_modal"), 8, inset, inset - 2],
		"Bubble": [Tokens.c("card_head"), clear, 12, inset, inset - 2],
		"SidePanel": [Tokens.c("panel"), Tokens.c("line"), 0, 1, 1],
		"Row": [clear, Tokens.c("line"), 8, 14, 9],
		"Menu": [Tokens.c("panel"), Tokens.c("line_modal"), 10, 10, 10],
		"Modal": [Tokens.c("panel"), Tokens.c("line_modal"), 12, dialog, dialog],
		# The same two around a `Popover`, which keeps `Popover.RING` of the
		# padding inside what scrolls.
		"PopMenu": [Tokens.c("panel"), Tokens.c("line_modal"), 10, 10 - Popover.RING, 10 - Popover.RING],
		"PopModal": [Tokens.c("panel"), Tokens.c("line_modal"), 12, dialog - Popover.RING,
			dialog - Popover.RING],
		"Banner": [Tokens.c("card_head"), Tokens.c("line_strong"), 8, inset, inset - 2],
		"Float": [Tokens.c("surface_float"), Tokens.c("line"), 12, 0, 0],
		"Bare": [clear, clear, 0, 0, 0],
		# The editor's shape and its two halves: close to their edges, so that
		# all of a workout shows without scrolling.
		"EditorShape": [Tokens.c("card"), Tokens.c("line"), 10, 1, 1],
		"EditorCard": [Tokens.c("card"), Tokens.c("line"), 10, 12, 9],
	}
	# A plan of the list: the followed ones have the accent's line.
	panels["PlanBox"] = [clear, Tokens.c("line"), 10, 14, 6]
	panels["PlanBoxFollowed"] = [clear, Tokens.c("accent"), 10, 14, 6]
	# The home page: today's frame, the ways into a ride and its slim rows.
	panels["HomeToday"] = [clear, Tokens.c("accent"), 10, 18, 13]
	panels["HomeTile"] = [Tokens.c("card"), Tokens.c("line"), 10, 11, 10]
	panels["HomeTileLead"] = [Tokens.c("card"), Tokens.c("accent"), 10, 14, 12]
	panels["HomeTileLarge"] = [Tokens.c("card"), Tokens.c("line"), 10, 14, 12]
	panels["HomeLine"] = [clear, Tokens.c("line"), 10, 15, 7]
	panels["HomeRow"] = [Tokens.c("card"), Tokens.c("line"), 10, 15, 8]
	for name in panels:
		var p: Array = panels[name]
		theme.set_type_variation(name, "PanelContainer")
		theme.set_stylebox("panel", name, pad(box(p[0], p[1], p[2]), p[3], p[4]))
	# The coach's drawer: a line at its left edge and a short, faint shadow.
	var drawer := theme.get_stylebox("panel", "SidePanel") as StyleBoxFlat
	drawer.set_border_width_all(0)
	drawer.border_width_left = 1
	drawer.content_margin_right = 0
	drawer.shadow_color = Tokens.c("drawer_shadow")
	drawer.shadow_size = Tokens.DRAWER_SHADOW
	drawer.shadow_offset = Vector2(-Tokens.DRAWER_SHADOW_SHIFT, 0)


## Radio buttons and check boxes: the engine's marks are made for one dark grey
## and vanish on these surfaces.
static func _marks(theme: Theme) -> void:
	for pair in [["radio_checked", true, true], ["radio_unchecked", true, false],
			["checked", false, true], ["unchecked", false, false]]:
		var mark := _mark(pair[1], pair[2])
		theme.set_icon(pair[0], "CheckBox", mark)
		theme.set_icon(str(pair[0]) + "_disabled", "CheckBox", mark)
	for state in ["normal", "hover", "pressed", "hover_pressed", "disabled"]:
		theme.set_stylebox(state, "CheckBox", pad(box(Color.TRANSPARENT, Color.TRANSPARENT, 6), 8, 4))
	theme.set_stylebox("focus", "CheckBox", focus_ring(6))
	for item in ["font_color", "font_pressed_color", "font_hover_color", "font_hover_pressed_color",
			"font_focus_color"]:
		theme.set_color(item, "CheckBox", Tokens.c("text"))
	theme.set_constant("h_separation", "CheckBox", 8)
	theme.set_font("font", "CheckBox", Fonts.face("regular"))
	theme.set_font_size("font_size", "CheckBox", Tokens.size("body"))


## A ring or a square frame, filled within when chosen.
static func _mark(round_one: bool, chosen: bool) -> ImageTexture:
	const SIDE := 16
	var image := Image.create_empty(SIDE, SIDE, false, Image.FORMAT_RGBA8)
	var edge := Tokens.c("accent" if chosen else "muted")
	for y in SIDE:
		for x in SIDE:
			var at := Vector2(x + 0.5, y + 0.5) - Vector2(SIDE, SIDE) / 2.0
			# The distance to the middle, round or square.
			var far := at.length() if round_one else maxf(absf(at.x), absf(at.y))
			var ring := clampf(7.5 - far, 0.0, 1.0) * clampf(far - 5.5, 0.0, 1.0)
			var heart := clampf(3.8 - far, 0.0, 1.0) if chosen else 0.0
			var cover := maxf(ring, heart)
			image.set_pixel(x, y, Color(edge, cover))
	return ImageTexture.create_from_image(image)


static func _inputs(theme: Theme) -> void:
	_marks(theme)
	for state in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color",
			"font_hover_pressed_color"]:
		theme.set_color(state, "LinkButton", Tokens.c("accent"))
	for state in ["normal", "read_only"]:
		theme.set_stylebox(state, "LineEdit", pad(box(Tokens.c("panel"), Tokens.c("line_strong")), 12, 8))
	theme.set_stylebox("focus", "LineEdit", field_ring(8))
	# Opaque: what lies under an open list is not to be read through it.
	theme.set_stylebox("panel", "PopupMenu", pad(box(Tokens.c("panel"), Tokens.c("line_strong")), 4, 4))
	theme.set_stylebox("hover", "PopupMenu", box(Color(Tokens.c("text"), 0.1), Color.TRANSPARENT, 6))
	for item in ["font_color", "font_hover_color"]:
		theme.set_color(item, "PopupMenu", Tokens.c("text"))
	theme.set_constant("v_separation", "PopupMenu", 12)
	theme.set_color("font_color", "LineEdit", Tokens.c("text"))
	theme.set_color("font_uneditable_color", "LineEdit", Tokens.c("text_soft"))
	theme.set_color("font_placeholder_color", "LineEdit", Tokens.c("muted"))
	theme.set_color("caret_color", "LineEdit", Tokens.c("text"))
	theme.set_color("selection_color", "LineEdit", Color(Tokens.c("accent"), 0.35))
	theme.set_font_size("font_size", "LineEdit", Tokens.size("input"))
	# A field of several lines, as a note's.
	theme.set_stylebox("normal", "TextEdit", pad(box(Tokens.c("bg"), Tokens.c("line_strong")), 10, 8))
	theme.set_stylebox("focus", "TextEdit", field_ring(8))
	theme.set_color("font_color", "TextEdit", Tokens.c("text"))
	theme.set_color("caret_color", "TextEdit", Tokens.c("text"))
	theme.set_color("selection_color", "TextEdit", Color(Tokens.c("accent"), 0.35))
	theme.set_font_size("font_size", "TextEdit", Tokens.size("body"))
	theme.set_color("font_placeholder_color", "TextEdit", Tokens.c("muted"))
	# A message to the coach (`GrowingField`, which sets the room above and under).
	theme.set_type_variation("Message", "TextEdit")
	for state in ["normal", "read_only"]:
		theme.set_stylebox(state, "Message", pad(box(Tokens.c("bg"), Tokens.c("line_strong")), 14, 8))
	theme.set_font("normal_font", "RichTextLabel", Fonts.face("regular"))
	theme.set_font("bold_font", "RichTextLabel", Fonts.face("semibold"))
	theme.set_font("mono_font", "RichTextLabel", Fonts.face("mono"))
	for item in ["normal_font_size", "bold_font_size", "mono_font_size"]:
		theme.set_font_size(item, "RichTextLabel", Tokens.size("body"))
	theme.set_color("default_color", "RichTextLabel", Tokens.c("text"))
	theme.set_color("selection_color", "RichTextLabel", Color(Tokens.c("accent"), 0.35))
	theme.set_constant("line_separation", "RichTextLabel", 3)
	theme.set_stylebox("normal", "RichTextLabel", StyleBoxEmpty.new())
	theme.set_stylebox("focus", "RichTextLabel", StyleBoxEmpty.new())
	theme.set_stylebox("panel", "TooltipPanel", pad(box(Tokens.c("card_head"), Tokens.c("line_strong"), 6), 10, 6))
	theme.set_color("font_color", "TooltipLabel", Tokens.c("text"))


static func _scroll(theme: Theme) -> void:
	for type in ["VScrollBar", "HScrollBar"]:
		var track := StyleBoxEmpty.new()
		track.content_margin_left = 3
		track.content_margin_right = 3
		track.content_margin_top = 3
		track.content_margin_bottom = 3
		theme.set_stylebox("scroll", type, track)
		theme.set_stylebox("scroll_focus", type, track)
		theme.set_stylebox("grabber", type, box(Color(Tokens.c("muted"), 0.3), Color.TRANSPARENT, 4))
		theme.set_stylebox("grabber_highlight", type, box(Color(Tokens.c("muted"), 0.55), Color.TRANSPARENT, 4))
		theme.set_stylebox("grabber_pressed", type, box(Color(Tokens.c("muted"), 0.7), Color.TRANSPARENT, 4))
	theme.set_stylebox("panel", "ScrollContainer", StyleBoxEmpty.new())
	theme.set_stylebox("focus", "ScrollContainer", StyleBoxEmpty.new())
