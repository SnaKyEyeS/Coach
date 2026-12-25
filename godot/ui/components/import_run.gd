class_name ImportRun
extends RefCounted
## The files the rider chose to import, taken in one after another, and what
## became of them. It is the shell's, so that leaving the screen does not stop
## it. A file that is refused gives no notice of its own when there are others:
## it is listed with the rest.

## A file is done with.
signal changed

## For a caller with no report of its own: every refused file gives a notice,
## not only a single one.
var says_every_refusal := false

var total := 0
var done := 0
## What came in, as the core answers it (`imported`), each with its file's name.
var came: Array[Dictionary] = []
## How many were there already.
var known := 0
## The core's sentence for each file it refused.
var refused := PackedStringArray()


func is_running() -> bool:
	return done < total


## Forgets what was said of the last files; not while they are being taken in.
func forget() -> void:
	if not is_running():
		total = 0
		done = 0
		came = []
		known = 0
		refused = PackedStringArray()


func start(core: CoreProxy, paths: PackedStringArray) -> void:
	if is_running() or paths.is_empty():
		return
	forget()
	total = paths.size()
	changed.emit()
	for path in paths:
		var result: Dictionary = await core.send({"import_file": {"path": path}})
		done += 1
		if result.get("ok", false):
			_keep(path.get_file(), result.get("answer"))
		else:
			var failure: Dictionary = result.get("failure", {})
			var why := str(failure.get("message", "The file could not be imported."))
			if failure.get("kind") in ["disconnected", "closed"]:
				# The others would only fail the same way.
				done = total
				refused.append("Stopped at %s: %s" % [path.get_file(), why])
				core.failed.emit(why)
				changed.emit()
				return
			refused.append(why if why.begins_with(path.get_file()) else "%s: %s" % [path.get_file(), why])
			if total == 1:
				core.failed.emit(why)
			elif says_every_refusal:
				core.failed.emit(refused[-1])
		changed.emit()


func _keep(file_name: String, answer: Variant) -> void:
	if not answer is Dictionary or not answer.has("imported"):
		return
	var imported: Dictionary = answer.imported
	if imported.has("ride") and imported.ride.is_known:
		known += 1
	came.append({"file": file_name, "imported": imported})
