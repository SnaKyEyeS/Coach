extends SceneTree
## Draws each world's picture for the app's world picker: picture.webp in the
## world's folder, 960x540, the rider in frame at the world's default light, at
## quality "medium". The place is the world script's PICTURE_AT (metres along the
## route), else the first of the route's capture points. `make_world_json.gd`
## then names the file in world.json: run it after this.
##
## Needs a window (run it inside the off-screen compositor,
## .plans/offscreen-rendering.md):
##   godot --path harness -s tools/make_pictures.gd -- [world...]

const VIEW := preload("../world_view.tscn")
const SIZE := Vector2i(960, 540)


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var names := Array(OS.get_cmdline_user_args())
	var failed := 0
	for id: String in (names if names else Array(World.ids())):
		var view: WorldView = VIEW.instantiate()
		view.manual = true
		view.silence_timeout = 0.0
		# Drawn at twice the size and scaled down: the thin blades come out clean.
		view.render_size = SIZE * 2
		root.add_child(view)
		await view.prepare(id)
		if not view.route:
			failed += 1
			view.free()
			continue
		var at: float = view.world.get_script().get_script_constant_map().get("PICTURE_AT",
			view.route.data.capture[0].at)
		view.settle(at)
		for i in 12:
			await process_frame
		await RenderingServer.frame_post_draw
		var image := view.scene.get_texture().get_image()
		image.resize(SIZE.x, SIZE.y, Image.INTERPOLATE_LANCZOS)
		image.convert(Image.FORMAT_RGB8)
		var path := view.world.dir().path_join("picture.webp")
		if image.save_webp(path, true, 0.86) != OK:
			failed += 1
		print("%s: %s at %d m, %d kB" % [id, path, at, FileAccess.get_file_as_bytes(path).size() / 1000])
		view.free()
	quit(1 if failed else 0)
