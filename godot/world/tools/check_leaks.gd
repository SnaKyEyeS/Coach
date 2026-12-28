extends SceneTree
## Builds two worlds one after the other, frees them and quits: what
## check_leaks.sh runs, to see that the engine finds nothing left over.

const VIEW := preload("../world_view.tscn")


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var names := Array(OS.get_cmdline_user_args())
	if names.is_empty():
		names = ["holloway", "hairpins"]
	var failed := 0
	for id: String in names:
		var view: WorldView = VIEW.instantiate()
		view.manual = true
		view.options = {"no-extras": "1", "density": "0.05"}
		root.add_child(view)
		await view.prepare(id)
		if not view.route:
			failed += 1
		view.free()
		await process_frame
	quit(1 if failed else 0)
