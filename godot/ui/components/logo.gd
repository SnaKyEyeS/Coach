class_name Logo
extends TextureRect
## The app's mark, a berg profile and a wheel, where the name stood. The name is
## still its tooltip and what a screen reader says. On the dark theme the tile of
## the artwork would blend into the bar, so the mark stands without it; on the
## light one the pale slices and the white wheel need it.

const TILED := preload("res://ui/design/logo/logo.svg")
const BARE := preload("res://ui/design/logo/mark.svg")
## The artwork leaves this share of its width free on each side.
const MARGIN := 8.0 / 128.0


func _init(side: float) -> void:
	if Tokens.dark:
		texture = BARE
	else:
		var inside := AtlasTexture.new()
		inside.atlas = TILED
		var whole := TILED.get_size()
		inside.region = Rect2(whole * MARGIN, whole * (1.0 - 2.0 * MARGIN))
		inside.filter_clip = true
		texture = inside
	expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	custom_minimum_size = Vector2(side, side)
	tooltip_text = "Coach"
	accessibility_name = "Coach"
	mouse_filter = Control.MOUSE_FILTER_STOP
