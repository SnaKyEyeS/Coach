extends SceneTree
## What other riders cost: draw calls, triangles and nodes of a frame with 0, 1,
## 10 and 20 others in a bunch ahead of the rider, the heaviest case for them.
## Two places a world (PICTURE_AT and a capture point away from it); the larger
## count of the two is told. Counts are exact on any machine; no times.
##
## Needs a window (an off-screen compositor, such as headless weston, serves):
##   godot --path harness -s tools/count_riders.gd -- [WORLD...]

const VIEW := preload("../world_view.tscn")
const COUNTS := [0, 1, 10, 20]


func _init() -> void:
	Engine.time_scale = 0.0
	_run.call_deferred()


func _run() -> void:
	var names := Array(OS.get_cmdline_user_args())
	for id: String in (names if names else Array(World.ids())):
		var view: WorldView = VIEW.instantiate()
		view.manual = true
		view.silence_timeout = 0.0
		view.render_size = Vector2i(1920, 1080)
		root.add_child(view)
		await view.prepare(id)
		var places: Array = view.route.data.capture
		var at := [float(view.world.get_script().get_script_constant_map().get("PICTURE_AT", places[0].at))]
		for place: Dictionary in places:
			if absf(place.at - at[0]) > 200.0:
				at.append(float(place.at))
				break
		var line := "%-15s" % id
		for count: int in COUNTS:
			if count > 0 and not view.has_method("set_riders"):
				break
			var most := [0, 0, 0]
			for s: float in at:
				if view.has_method("set_riders"):
					view.call("set_riders", bunch(s, count))
				view.settle(s)
				for frame in 16:
					await process_frame
				await RenderingServer.frame_post_draw
				var rid := view.scene.get_viewport_rid()
				var seen := [
					RenderingServer.viewport_get_render_info(rid, RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE,
						RenderingServer.VIEWPORT_RENDER_INFO_DRAW_CALLS_IN_FRAME),
					RenderingServer.viewport_get_render_info(rid, RenderingServer.VIEWPORT_RENDER_INFO_TYPE_VISIBLE,
						RenderingServer.VIEWPORT_RENDER_INFO_PRIMITIVES_IN_FRAME),
					view.scene.find_children("*", "", true, false).size()]
				for k in 3:
					most[k] = maxi(most[k], seen[k])
			line += " | %2d: %4d draws %7d tris %4d nodes" % [count, most[0], most[1], most[2]]
		print(line)
		view.free()
		await process_frame
	quit()


## `n` riders two abreast from 3 m ahead of `s`, and the rider himself.
static func bunch(s: float, n: int) -> Array:
	if n == 0:
		return []
	var out := [{"id": "me", "along_m": s, "aside_m": 0.5, "speed_mps": 0.0, "power_w": 180.0}]
	for i in n:
		out.append({"id": "b%d" % (i + 1), "along_m": s + 3.0 + 2.2 * (i / 2), "aside_m": -0.5 if i % 2 == 0 else 0.5,
			"speed_mps": 0.0, "power_w": 180.0, "colour": i + 1})
	return out
