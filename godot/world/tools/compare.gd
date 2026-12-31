extends SceneTree
## Stills for side-by-sides between levels and switches. Time is stopped (no
## wind, no drifting cloud shadows, the rider posed by `settle` alone), so two
## runs of the same code give the same picture and any difference is the code's.
## Two places a world: its PICTURE_AT and the first of the route's capture
## points well away from it.
##
## Needs a window (an off-screen compositor serves); the renderer is the engine's:
##   godot --path harness [--rendering-method forward_plus] -s tools/compare.gd -- OUT WORLD,WORLD LABEL:QUALITY[:key=value+key]...
## Writes OUT/WORLD-PLACE-LABEL.png, 1920x1080.

const VIEW := preload("../world_view.tscn")
const SIZE := Vector2i(1920, 1080)


func _init() -> void:
	Engine.time_scale = 0.0
	_run.call_deferred()


func _run() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() < 3:
		push_error("compare: OUT WORLDS LABEL:QUALITY[:key=value+key]...")
		quit(1)
		return
	var out := args[0]
	DirAccess.make_dir_recursive_absolute(out)
	var failed := 0
	for id: String in args[1].split(","):
		for variant: String in args.slice(2):
			var part := variant.split(":")
			var view: WorldView = VIEW.instantiate()
			view.manual = true
			view.silence_timeout = 0.0
			view.render_size = SIZE
			if part.size() > 2:
				for pair: String in part[2].split("+"):
					view.options[pair.get_slice("=", 0)] = pair.get_slice("=", 1) if "=" in pair else "1"
			root.add_child(view)
			await view.prepare(id, "", part[1])
			if not view.route:
				failed += 1
				view.free()
				continue
			var places: Array = view.route.data.capture
			var at := [view.world.get_script().get_script_constant_map().get("PICTURE_AT", places[0].at)]
			for place: Dictionary in places:
				if absf(place.at - at[0]) > 200.0:
					at.append(place.at)
					break
			for i in at.size():
				view.settle(at[i])
				for frame in 16:
					await process_frame
				await RenderingServer.frame_post_draw
				var path := out.path_join("%s-%d-%s.png" % [id, i + 1, part[0]])
				if view.scene.get_texture().get_image().save_png(path) != OK:
					failed += 1
				print("saved ", path)
			view.free()
			await process_frame
	quit(1 if failed else 0)
