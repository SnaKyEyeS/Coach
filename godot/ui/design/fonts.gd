class_name Fonts
## The bundled IBM Plex faces (OFL, see `ui/fonts/OFL.txt`).
##
## Text is antialiased in greyscale with light hinting: subpixel text puts colour
## fringes on the numerals once the interface is zoomed or a screen is rotated or
## scaled by the compositor, and it matches the browser rendering of the mock-ups
## less well. Its digits all have the same width, so numbers do not jitter.

const FILES := {
	"light": "res://ui/fonts/IBMPlexSans-Light.ttf",
	"regular": "res://ui/fonts/IBMPlexSans-Regular.ttf",
	"medium": "res://ui/fonts/IBMPlexSans-Medium.ttf",
	"semibold": "res://ui/fonts/IBMPlexSans-SemiBold.ttf",
	"mono": "res://ui/fonts/IBMPlexMono-Regular.ttf",
}

static var antialiasing := TextServer.FONT_ANTIALIASING_GRAY
static var _faces := {}
static var _tracked := {}


static func face(weight := "regular") -> FontFile:
	if not _faces.has(weight):
		var file := FontFile.new()
		var error := file.load_dynamic_font(FILES[weight])
		assert(error == OK, "font missing: " + weight)
		file.antialiasing = antialiasing
		file.hinting = TextServer.HINTING_LIGHT
		file.subpixel_positioning = TextServer.SUBPIXEL_POSITIONING_AUTO
		_faces[weight] = file
	return _faces[weight]


## A face with letter spacing in logical pixels.
static func tracked(weight: String, spacing: int) -> Font:
	if spacing == 0:
		return face(weight)
	var key := "%s %d" % [weight, spacing]
	if not _tracked.has(key):
		var variation := FontVariation.new()
		variation.base_font = face(weight)
		variation.spacing_glyph = spacing
		_tracked[key] = variation
	return _tracked[key]


## For the capture tool that compares the two kinds of antialiasing.
static func reset(kind: int) -> void:
	antialiasing = kind as TextServer.FontAntialiasing
	_faces.clear()
	_tracked.clear()
