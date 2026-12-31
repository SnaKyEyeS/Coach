extends PanelContainer
## The home page's fitness: today's three figures, a curve of the last weeks, and
## by a press anywhere on it the full chart. Without anything to show it says why
## in a line. All of it is the core's (`fitness`).

signal wanted

const Parts := preload("res://ui/screens/home/home_parts.gd")
const CardCurve := preload("res://ui/components/fitness_curve.gd")
const LineKey := preload("res://ui/components/line_key.gd")

## The width beside the week.
const WIDTH := 290


func _init(card: CoreTypes.FitnessCard) -> void:
	name = "Fitness card"
	theme_type_variation = "HomeTile"
	var title := UI.expand(UI.caps(card.title_text))
	if card.empty_text != null:
		add_child(UI.vbox(6, [title, UI.paragraph(card.empty_text, "Muted", 1.3)]))
		return
	var open := UI.label(card.open_label + " ›", "Small")
	open.add_theme_color_override("font_color", Tokens.c("accent"))
	var figures := UI.hbox(8)
	for figure in card.figures:
		figures.add_child(UI.expand(_figure(figure)))
	var box := UI.vbox(5, [UI.hbox(8, [title, open]), figures])
	var curve := card.curve
	if curve != null:
		box.add_child(UI.expand_down(CardCurve.new(curve)))
		box.add_child(UI.hbox(12, [LineKey.new(curve.fitness_label, Tokens.c("accent")),
			UI.expand(LineKey.new(curve.fatigue_label, Tokens.c("muted"))),
			UI.label(curve.period_label, "TinyMuted")]))
	var press := Pressable.new(box)
	press.name = "Open fitness"
	press.set_meta("focus_key", "fitness")
	press.pressed.connect(func() -> void: wanted.emit())
	add_child(press)


func _figure(figure: CoreTypes.FitnessFigure) -> Control:
	var caption := Parts.line(figure.note_text, "SmallMuted")
	if figure.colour != null:
		caption.add_theme_color_override("font_color", Tokens.c(figure.colour))
	return UI.vbox(0, [UI.label(figure.label, "TinyMuted"), UI.label(figure.value_text, "Title"),
		caption])
