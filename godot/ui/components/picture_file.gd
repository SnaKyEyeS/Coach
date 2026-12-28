extends RefCounted
## A picture that is a file of the computer and not part of the project, as the
## worlds' are: read from its bytes, once.

## By path: a page is made anew at every change.
static var _textures := {}


## The picture at `path`, or null: none is named, or it cannot be read.
static func texture(path: Variant) -> Texture2D:
	if path == null:
		return null
	var name_of := str(path)
	if not _textures.has(name_of):
		var image := read(name_of)
		if image == null:
			return null
		image.generate_mipmaps()
		_textures[name_of] = ImageTexture.create_from_image(image)
	return _textures[name_of]


static func read(path: String) -> Image:
	if not FileAccess.file_exists(path):
		return null
	var bytes := FileAccess.get_file_as_bytes(path)
	var image := Image.new()
	var result := ERR_FILE_UNRECOGNIZED
	match path.get_extension().to_lower():
		"webp":
			result = image.load_webp_from_buffer(bytes)
		"jpg", "jpeg":
			result = image.load_jpg_from_buffer(bytes)
		"png":
			result = image.load_png_from_buffer(bytes)
	return image if result == OK else null
