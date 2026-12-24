extends TestCase
## Ending: the watcher that ends an app which does not come to an end, and the
## leaving of the core before it.

const Quit := preload("res://ui/quit.gd")


func _wait_gone(pid: int, seconds: float) -> bool:
	var until := Time.get_ticks_msec() + int(seconds * 1000.0)
	while OS.is_process_running(pid) and Time.get_ticks_msec() < until:
		await get_tree().create_timer(0.05).timeout
	return not OS.is_process_running(pid)


func test_a_process_that_does_not_end_is_ended() -> void:
	if OS.get_name() != "Linux":
		check(true, "nothing to watch with")
		return
	var lingering := OS.create_process("sleep", ["20"])
	var watcher := Quit.watch(lingering, 0.3)
	check(OS.is_process_running(lingering), "left alone until the deadline")
	check(await _wait_gone(lingering, 4.0), "ended after it")
	check(await _wait_gone(watcher, 2.0), "and no watcher is left")


func test_the_watcher_goes_with_a_process_that_ends_by_itself() -> void:
	if OS.get_name() != "Linux":
		check(true, "nothing to watch with")
		return
	var short := OS.create_process("sleep", ["0.2"])
	var watcher := Quit.watch(short, 30.0)
	check(await _wait_gone(short, 4.0), "ended by itself")
	check(await _wait_gone(watcher, 2.0), "the watcher does not wait for the deadline")


func test_leaving_takes_the_client_off_the_tree() -> void:
	var stage := Stage.new(Vector2i(1440, 900), "mockup", "ready", "dark")
	add_child(stage)
	_stage = stage
	await stage.frames(3)
	var backend := stage.core.backend
	stage.core.leave()
	stage.core.leave()
	check(not backend.is_inside_tree(), "off the tree, so disconnected")
