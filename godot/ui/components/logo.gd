class_name Logo
extends TextureRect
## The app's mark, a berg profile and a wheel, without the tile its icon has,
## where the name stood. It is a drawing only: the button around it in the top
## bar has the name. On the light theme the wheel is drawn in the text's colour and the two
## pale slices a shade deeper, or they would fade into the bar.

## The corner of the rounded square that clips the drawing, as a share of its
## side: the file's `rx` over its side.
const CORNER := 26.0 / 112.0
## The file's own text, from which it is drawn.
const MARK := preload("res://ui/design/logo/mark.svg")
## It is drawn this many times its file's size and scaled down, which keeps its
## slanted edges smooth at any zoom: at the size shown they come out in steps.
const SHARPNESS := 2.0
## In the file: the wheel, and the two pale slices.
const WHEEL := "#eceff4"
const PALE_GREY := "#b9c2cf"
const PALE_SAND := "#e6d3a3"
## Those two on a light ground.
const DEEP_GREY := "#959fb2"
const DEEP_SAND := "#d6b866"


## The corner of the mark's outline when it is `side` wide.
static func corner(side: float) -> int:
	return roundi(side * CORNER)


func _init(side: int) -> void:
	var drawing: String = MARK.get_source()
	if not Tokens.dark:
		drawing = drawing.replace(WHEEL, "#" + Tokens.c("text").to_html(false)) \
			.replace(PALE_GREY, DEEP_GREY).replace(PALE_SAND, DEEP_SAND)
	var image := Image.new()
	image.load_svg_from_string(drawing, SHARPNESS)
	# Else the clear pixels, which are black, darken its edges when scaled.
	image.fix_alpha_edges()
	image.generate_mipmaps()
	texture = ImageTexture.create_from_image(image)
	texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	custom_minimum_size = Vector2(side, side)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
