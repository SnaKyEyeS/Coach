extends RefCounted
## What the parts of the home page are made of alike.


## One line that is cut with an ellipsis where it does not fit.
static func line(text: String, variation := "") -> Label:
	var node := UI.label(text, variation)
	node.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	node.clip_text = true
	node.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return node


## The button of an offer: filled where the core advises it.
static func offer_button(offer: CoreTypes.Offer, pressed: Callable, key: String,
		height := Tokens.TARGET, variation := "") -> Button:
	var look := "Primary" if offer.is_advised else variation
	var button := UI.button(offer.label, look, func() -> void: pressed.call(offer), height)
	button.set_meta("focus_key", key)
	return button


static func middle(node: Control) -> Control:
	node.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return node


static func bottom(node: Control) -> Control:
	node.size_flags_vertical = Control.SIZE_SHRINK_END
	return node


## A heading of a card that stands out: today's.
static func accent_caps(text: String) -> Label:
	var node := UI.caps(text)
	node.add_theme_color_override("font_color", Tokens.c("accent"))
	return node


## The shape of a workout in a frame, as a picture of it.
static func workout_frame(blocks: Array, high: float, pad: int) -> PanelContainer:
	var frame := PanelContainer.new()
	frame.add_theme_stylebox_override("panel", ThemeBuilder.pad(
		ThemeBuilder.box(Color.TRANSPARENT, Tokens.c("line"), 8), pad, pad))
	frame.add_child(ProfileView.new(blocks, high - 2.0 * pad, 2.0, 2.0, "Workout profile"))
	return frame


## The blocks of the core as `ProfileView` takes them.
static func raw_blocks(blocks: Array[CoreTypes.Block]) -> Array:
	return blocks.map(func(block: CoreTypes.Block) -> Dictionary: return block.raw)
