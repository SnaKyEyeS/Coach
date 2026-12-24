extends SceneTree
## Rides that end while the world is still being built, and the app closed then.
## Run by `slot_test.sh`, which puts a time limit on each run.
##   -- ends            30 ends: 0.5, 2.5 and 6 s into a build, ten times each
##   -- close SECONDS   the app itself (with its own arguments), closed then
##   -- ready           one world, to the first drawn frame

const AFTER := [0.5, 2.5, 6.0]
const TIMES := 10
const WORLDS := ["flemish_sky", "holloway", "larch_climb", "hairpins", "poster_country"]
## A main loop that stands still this long is taken for hung.
const PATIENCE_S := 40.0

var _beat := Time.get_ticks_msec()
var _watch := Thread.new()
var _over := false


func _initialize() -> void:
	_watch.start(_watchdog)
	_go.call_deferred()


func _watchdog() -> void:
	while not _over:
		OS.delay_msec(200)
		if Time.get_ticks_msec() - _beat > PATIENCE_S * 1000.0:
			printerr("slot-test: HUNG")
			OS.kill(OS.get_process_id())


func _process(_delta: float) -> bool:
	_beat = Time.get_ticks_msec()
	return false


func _finalize() -> void:
	_over = true
	_watch.wait_to_finish()


func _go() -> void:
	var args := OS.get_cmdline_user_args()
	var mode := args[0] if args else "ends"
	if mode == "close":
		await _close(float(args[1]))
		return
	var builds: GDScript = load("res://world/core/world_build.gd")
	var slot: Control = (load("res://ui/screens/ride/world_slot.gd") as GDScript).new()
	root.add_child(slot)
	if mode == "ready":
		var t := Time.get_ticks_msec()
		slot.show_world(WORLDS[0], WORLDS[0])
		await Signal(slot, "settled")
		print("slot-test: drawn after %.1f s, settled %s" % [(Time.get_ticks_msec() - t) / 1000.0, slot.is_settled()])
		quit()
		return
	var number := 0
	var worst := 0
	for after: float in AFTER:
		for i in TIMES:
			# The last one's build has ended, so that the time is of this one.
			while builds.any_retired():
				await process_frame
			var id: String = WORLDS[number % WORLDS.size()]
			number += 1
			var t := Time.get_ticks_msec()
			slot.show_world(id, id)
			while Time.get_ticks_msec() - t < after * 1000.0:
				await process_frame
			var was_settled: bool = slot.is_settled()
			var ended := Time.get_ticks_msec()
			slot.release()
			await process_frame
			var held := Time.get_ticks_msec() - ended
			worst = maxi(worst, held)
			print("slot-test: %2d %s ended at %.1f s (%s), next frame after %d ms"
				% [number, id, after, "built" if was_settled else "building", held])
	print("slot-test: %d ends, worst next frame %d ms: PASSED" % [number, worst])
	quit()


func _close(after: float) -> void:
	var app: Node = load("res://ui/main.tscn").instantiate()
	root.add_child(app)
	var t := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t < after * 1000.0:
		await process_frame
	var world: Variant = (app.get("shell") as Shell).world
	print("slot-test: closing at %.1f s, world %s" % [after,
		"none" if not world else ("built" if world.is_settled() else "building")])
	print("slot-test: close-at %f" % Time.get_unix_time_from_system())
	app.propagate_notification(Node.NOTIFICATION_WM_CLOSE_REQUEST)
